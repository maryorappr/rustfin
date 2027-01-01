//! Minimal libmpv client/render API binding. All libmpv FFI lives here; the OpenGL
//! FFI that saves and restores Slint's state is in `gl_state.rs`.
use libloading::Library;
use slint::GraphicsAPI;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const END_FILE: c_int = 7;
const END_FILE_ERROR: c_int = 4;
const PROPERTY_CHANGE: c_int = 22;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const FORMAT_STRING: c_int = 1;
const PARAM_API: c_int = 1;
const PARAM_INIT: c_int = 2;
const PARAM_FBO: c_int = 3;
const PARAM_FLIP: c_int = 4;
const PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;

type Handle = *mut c_void;
type Context = *mut c_void;

#[repr(C)]
struct Param {
    kind: c_int,
    data: *mut c_void,
}
#[repr(C)]
struct GlInit {
    get_proc: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    user: *mut c_void,
}
#[repr(C)]
struct Fbo {
    name: c_int,
    width: c_int,
    height: c_int,
    format: c_int,
}
#[repr(C)]
struct RawEvent {
    kind: c_int,
    error: c_int,
    user: u64,
    data: *mut c_void,
}
/// Leading fields of mpv_event_end_file.
#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
}
#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

pub enum Event {
    Paused(bool),
    Time(f64),
    Decoder(String),
    Failure(String),
}

type Signal = Box<dyn Fn() + Send + Sync>;

struct Api {
    create: unsafe extern "C" fn() -> Handle,
    init: unsafe extern "C" fn(Handle) -> c_int,
    destroy: unsafe extern "C" fn(Handle),
    set_option: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    command_async: unsafe extern "C" fn(Handle, u64, *const *const c_char) -> c_int,
    property_async: unsafe extern "C" fn(Handle, u64, *const c_char, c_int, *mut c_void) -> c_int,
    observe: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int,
    wait: unsafe extern "C" fn(Handle, f64) -> *mut RawEvent,
    wakeup: unsafe extern "C" fn(Handle, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void),
    error: unsafe extern "C" fn(c_int) -> *const c_char,
    render_create: unsafe extern "C" fn(*mut Context, Handle, *mut Param) -> c_int,
    render_notify:
        unsafe extern "C" fn(Context, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void),
    render_update: unsafe extern "C" fn(Context) -> u64,
    render: unsafe extern "C" fn(Context, *mut Param) -> c_int,
    render_free: unsafe extern "C" fn(Context),
    // Keeps all function pointers valid; dropped after the handle is destroyed.
    _library: Library,
}

impl Api {
    fn load() -> Result<Self, String> {
        #[cfg(windows)]
        let library = {
            use libloading::os::windows::{
                LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, Library as WinLibrary,
            };
            // SAFETY: only the installed application/system DLL directories are searched.
            unsafe { WinLibrary::load_with_flags("libmpv-2.dll", LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }
                .map(Library::from)
        };
        #[cfg(not(windows))]
        let library = {
            // SAFETY: the system library is loaded by its soname.
            unsafe { Library::new("libmpv.so.2") }
        };
        let library =
            library.map_err(|e| format!("load libmpv-2.dll beside the executable: {e}"))?;
        macro_rules! symbol {
            ($name:literal) => {{
                // SAFETY: signatures below match mpv/client.h and mpv/render.h.
                *unsafe { library.get($name) }.map_err(|e| format!("libmpv symbol: {e}"))?
            }};
        }
        Ok(Self {
            create: symbol!(b"mpv_create\0"),
            init: symbol!(b"mpv_initialize\0"),
            destroy: symbol!(b"mpv_terminate_destroy\0"),
            set_option: symbol!(b"mpv_set_option_string\0"),
            command_async: symbol!(b"mpv_command_async\0"),
            property_async: symbol!(b"mpv_set_property_async\0"),
            observe: symbol!(b"mpv_observe_property\0"),
            wait: symbol!(b"mpv_wait_event\0"),
            wakeup: symbol!(b"mpv_set_wakeup_callback\0"),
            error: symbol!(b"mpv_error_string\0"),
            render_create: symbol!(b"mpv_render_context_create\0"),
            render_notify: symbol!(b"mpv_render_context_set_update_callback\0"),
            render_update: symbol!(b"mpv_render_context_update\0"),
            render: symbol!(b"mpv_render_context_render\0"),
            render_free: symbol!(b"mpv_render_context_free\0"),
            _library: library,
        })
    }
    fn check(&self, code: c_int, action: &str) -> Result<(), String> {
        if code >= 0 {
            return Ok(());
        }
        // SAFETY: mpv_error_string returns a permanent NUL-terminated string.
        let text = unsafe { CStr::from_ptr((self.error)(code)) }.to_string_lossy();
        Err(format!("{action}: {text} ({code})"))
    }
}

pub struct Player {
    // The context must be freed before the player and the library.
    context: Context,
    handle: Handle,
    api: Api,
    wake: Box<Signal>,
    frame: Box<Signal>,
    pub paused: bool,
}

unsafe extern "C" fn signal(user: *mut c_void) {
    // SAFETY: registrations are detached before the stable boxes are dropped.
    let callback = unsafe { &*user.cast::<Signal>() };
    callback();
}

unsafe extern "C" fn get_proc(user: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: `user` points to the Slint resolver borrowed by create_renderer, so it
    // is only valid during mpv_render_context_create. render_gl.h does not promise
    // that mpv stops calling this afterwards. We assume it does: mpv's loader runs
    // during creation, and no later calls were seen during playback.
    let resolver = unsafe { &*user.cast::<&dyn Fn(&CStr) -> *const c_void>() };
    // SAFETY: mpv passes a valid C string for each GL symbol.
    resolver(unsafe { CStr::from_ptr(name) }).cast_mut()
}

impl Player {
    pub fn new(
        event_signal: impl Fn() + Send + Sync + 'static,
        frame_signal: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let api = Api::load()?;
        // SAFETY: the process uses the C numeric locale and mpv_create has no pointer arguments.
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create failed".into());
        }
        let player = Self {
            context: ptr::null_mut(),
            handle,
            api,
            wake: Box::new(Box::new(event_signal)),
            frame: Box::new(Box::new(frame_signal)),
            paused: false,
        };
        for (name, value) in [
            (c"load-scripts", c"no"),
            (c"ytdl", c"no"),
            (c"input-default-bindings", c"no"),
            (c"input-vo-keyboard", c"no"),
            (c"hwdec", c"auto-safe"),
            (c"vo", c"libmpv"),
            (c"idle", c"yes"),
            (c"keep-open", c"yes"),
            // draw() does not block until a frame is due. Without this, mpv would hand
            // frames over early to allow for that wait and A/V sync would be slightly off.
            (c"video-timing-offset", c"0"),
        ] {
            // SAFETY: all strings and the handle are valid during the call.
            player.api.check(
                unsafe { (player.api.set_option)(handle, name.as_ptr(), value.as_ptr()) },
                "mpv option",
            )?;
        }
        // SAFETY: initialized once after setting pre-init options.
        player
            .api
            .check(unsafe { (player.api.init)(handle) }, "mpv_initialize")?;
        let user = ptr::from_ref::<Signal>(&player.wake).cast_mut().cast();
        // SAFETY: the boxed callback stays in place until unregistered in Drop.
        unsafe { (player.api.wakeup)(handle, Some(signal), user) };
        for (id, name, format) in [
            (1, c"pause", FORMAT_FLAG),
            (2, c"time-pos", FORMAT_DOUBLE),
            (3, c"hwdec-current", FORMAT_STRING),
        ] {
            // SAFETY: property names are valid NUL-terminated C strings.
            player.api.check(
                unsafe { (player.api.observe)(handle, id, name.as_ptr(), format) },
                "observe property",
            )?;
        }
        Ok(player)
    }

    pub fn create_renderer(&mut self, api: &GraphicsAPI) -> Result<(), String> {
        let GraphicsAPI::NativeOpenGL { get_proc_address } = api else {
            return Err("Slint did not supply desktop OpenGL".into());
        };
        if !self.context.is_null() {
            return Ok(());
        }
        let resolver: &dyn Fn(&CStr) -> *const c_void = *get_proc_address;
        let mut gl = GlInit {
            get_proc,
            user: ptr::from_ref(&resolver).cast_mut().cast(),
        };
        let mut params = [
            Param {
                kind: PARAM_API,
                data: c"opengl".as_ptr().cast_mut().cast(),
            },
            Param {
                kind: PARAM_INIT,
                data: ptr::from_mut(&mut gl).cast(),
            },
            Param {
                kind: 0,
                data: ptr::null_mut(),
            },
        ];
        // SAFETY: the context is current in Slint's rendering notifier; all
        // parameters (including the GL resolver) live for the whole call.
        self.api.check(
            unsafe {
                (self.api.render_create)(&mut self.context, self.handle, params.as_mut_ptr())
            },
            "create OpenGL renderer",
        )?;
        let user = ptr::from_ref::<Signal>(&self.frame).cast_mut().cast();
        // SAFETY: frame box stays valid until unregistering in teardown.
        unsafe { (self.api.render_notify)(self.context, Some(signal), user) };
        Ok(())
    }

    pub fn draw(&self, width: u32, height: u32) -> Result<(), String> {
        if self.context.is_null() || width == 0 || height == 0 {
            return Ok(());
        }
        // SAFETY: the GL context is current; only render API functions are
        // called here. Slint clears before this and paints UI afterwards.
        unsafe { (self.api.render_update)(self.context) };
        let mut target = Fbo {
            name: 0,
            width: width.try_into().map_err(|_| "width overflow")?,
            height: height.try_into().map_err(|_| "height overflow")?,
            format: 0,
        };
        let mut flip: c_int = 1;
        // Do not let mpv sleep on the UI thread until the frame is due.
        let mut block: c_int = 0;
        let mut params = [
            Param {
                kind: PARAM_FBO,
                data: ptr::from_mut(&mut target).cast(),
            },
            Param {
                kind: PARAM_FLIP,
                data: ptr::from_mut(&mut flip).cast(),
            },
            Param {
                kind: PARAM_BLOCK_FOR_TARGET_TIME,
                data: ptr::from_mut(&mut block).cast(),
            },
            Param {
                kind: 0,
                data: ptr::null_mut(),
            },
        ];
        // SAFETY: Slint draws to the default framebuffer; target, flip and block
        // live through the synchronous call with the same current GL context.
        self.api.check(
            unsafe { (self.api.render)(self.context, params.as_mut_ptr()) },
            "render video",
        )
    }

    pub fn teardown(&mut self) {
        if !self.context.is_null() {
            // SAFETY: callback is detached before freeing; Slint keeps the same
            // GL context current for RenderingTeardown.
            unsafe {
                (self.api.render_notify)(self.context, None, ptr::null_mut());
                (self.api.render_free)(self.context);
            }
            self.context = ptr::null_mut();
        }
    }

    pub fn load(&self, path: &Path) -> Result<(), String> {
        let text = path.to_str().ok_or("file path is not valid Unicode")?;
        let path = CString::new(text).map_err(|_| "NUL byte in file path")?;
        let args = [c"loadfile".as_ptr(), path.as_ptr(), ptr::null()];
        // SAFETY: command_async copies all arguments before returning.
        self.api.check(
            unsafe { (self.api.command_async)(self.handle, 0, args.as_ptr()) },
            "load file",
        )
    }

    pub fn toggle_pause(&self) -> Result<(), String> {
        let mut value: c_int = i32::from(!self.paused);
        // SAFETY: property_async copies the input before returning.
        self.api.check(
            unsafe {
                (self.api.property_async)(
                    self.handle,
                    0,
                    c"pause".as_ptr(),
                    FORMAT_FLAG,
                    ptr::from_mut(&mut value).cast(),
                )
            },
            "toggle pause",
        )
    }

    pub fn events(&mut self, mut emit: impl FnMut(Event)) {
        loop {
            // SAFETY: mpv_wait_event with zero timeout does not block; event
            // data stays valid until the next wait call on this handle.
            let raw = unsafe { (self.api.wait)(self.handle, 0.0) };
            if raw.is_null() {
                break;
            }
            // SAFETY: mpv guarantees a valid pointer for every returned event.
            let event = unsafe { &*raw };
            if event.kind == 0 {
                break;
            }
            if event.kind == PROPERTY_CHANGE && !event.data.is_null() {
                // SAFETY: the property event data follows mpv_event_property layout.
                let prop = unsafe { &*event.data.cast::<RawProperty>() };
                if prop.data.is_null() {
                    continue;
                }
                match (event.user, prop.format) {
                    (1, FORMAT_FLAG) => {
                        // SAFETY: MPV_FORMAT_FLAG holds a C int.
                        self.paused = unsafe { *prop.data.cast::<c_int>() } != 0;
                        emit(Event::Paused(self.paused));
                    }
                    (2, FORMAT_DOUBLE) => {
                        // SAFETY: MPV_FORMAT_DOUBLE holds a C double.
                        emit(Event::Time(unsafe { *prop.data.cast::<f64>() }));
                    }
                    (3, FORMAT_STRING) => {
                        // SAFETY: MPV_FORMAT_STRING holds a char pointer.
                        let text = unsafe { *prop.data.cast::<*const c_char>() };
                        if !text.is_null() {
                            // SAFETY: string is valid until the next wait call.
                            emit(Event::Decoder(
                                unsafe { CStr::from_ptr(text) }
                                    .to_string_lossy()
                                    .into_owned(),
                            ));
                        }
                    }
                    _ => {}
                }
            } else if event.kind == END_FILE && !event.data.is_null() {
                // SAFETY: END_FILE data starts with the RawEndFile fields.
                let end = unsafe { &*event.data.cast::<RawEndFile>() };
                if end.reason == END_FILE_ERROR
                    && let Err(error) = self.api.check(end.error, "play file")
                {
                    emit(Event::Failure(error));
                }
            } else if event.error < 0 {
                emit(Event::Failure(
                    self.api.check(event.error, "mpv event").unwrap_err(),
                ));
            }
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        assert!(
            self.context.is_null(),
            "GL renderer must be freed while Slint's context is current"
        );
        // SAFETY: unregister is synchronized by mpv; destroying the handle
        // waits for mpv threads before callback boxes and DLL are released.
        unsafe {
            (self.api.wakeup)(self.handle, None, ptr::null_mut());
            (self.api.destroy)(self.handle);
        }
    }
}

// Coalesce callbacks so fast video frames cannot flood the UI event queue.
pub fn queue_ui(pending: &Arc<AtomicBool>, dispatch: fn()) {
    if !pending.swap(true, Ordering::AcqRel) {
        let queued = Arc::clone(pending);
        if slint::invoke_from_event_loop(move || {
            queued.store(false, Ordering::Release);
            dispatch();
        })
        .is_err()
        {
            pending.store(false, Ordering::Release);
        }
    }
}

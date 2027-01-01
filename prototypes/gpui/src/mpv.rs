//! Minimal libmpv client and software render API binding. Adapted from
//! `prototypes/slint/src/mpv.rs`: the OpenGL path is replaced by
//! `MPV_RENDER_API_TYPE_SW`, which copies each frame into a BGRA buffer.
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;

const END_FILE: c_int = 7;
const END_FILE_ERROR: c_int = 4;
const PROPERTY_CHANGE: c_int = 22;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const FORMAT_STRING: c_int = 1;
const PARAM_API: c_int = 1;
const PARAM_SW_SIZE: c_int = 17;
const PARAM_SW_FORMAT: c_int = 18;
const PARAM_SW_STRIDE: c_int = 19;
const PARAM_SW_POINTER: c_int = 20;
const PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
/// mpv_render_context_update() flag: a new video frame is ready to render.
const RENDER_UPDATE_FRAME: u64 = 1;

type Handle = *mut c_void;
type Context = *mut c_void;

#[repr(C)]
struct Param {
    kind: c_int,
    data: *mut c_void,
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
/// Layout of mpv_event_property.
#[repr(C)]
struct RawProperty {
    _name: *const c_char,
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
    // The render context must be freed before the handle is destroyed.
    context: Context,
    handle: Handle,
    api: Api,
    wake: Box<Signal>,
    frame: Box<Signal>,
    pub paused: bool,
}

/// Called by mpv on one of its own threads. It only forwards a wake-up.
unsafe extern "C" fn signal(user: *mut c_void) {
    // SAFETY: the registration is detached before the stable box is dropped.
    let callback = unsafe { &*user.cast::<Signal>() };
    callback();
}

impl Player {
    pub fn new(
        event_signal: impl Fn() + Send + Sync + 'static,
        frame_signal: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let api = Api::load()?;
        // SAFETY: mpv_create has no pointer arguments; its null result is checked.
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

    /// Creates the software render context. Must happen before `load`, because
    /// vo=libmpv fails if a file opens before a render context exists.
    pub fn create_renderer(&mut self) -> Result<(), String> {
        if !self.context.is_null() {
            return Ok(());
        }
        let mut params = [
            Param {
                kind: PARAM_API,
                data: c"sw".as_ptr().cast_mut().cast(),
            },
            Param {
                kind: 0,
                data: ptr::null_mut(),
            },
        ];
        // SAFETY: the handle is initialized; the parameters live for the whole call.
        self.api.check(
            unsafe {
                (self.api.render_create)(&mut self.context, self.handle, params.as_mut_ptr())
            },
            "create software renderer",
        )?;
        let user = ptr::from_ref::<Signal>(&self.frame).cast_mut().cast();
        // SAFETY: the frame box stays valid until the callback is detached in teardown.
        unsafe { (self.api.render_notify)(self.context, Some(signal), user) };
        Ok(())
    }

    /// Renders the current frame at `width` x `height` physical pixels into a new
    /// BGRA buffer. Without `force`, nothing is rendered unless mpv reports a new
    /// frame. `force` is used when the target size changes.
    pub fn draw(&self, width: u32, height: u32, force: bool) -> Result<Option<Vec<u8>>, String> {
        if self.context.is_null() || width == 0 || height == 0 {
            return Ok(None);
        }
        // SAFETY: the render context is valid until teardown. This runs on the UI thread,
        // which renders, and never from mpv's update callback, as render.h requires. The
        // call reads mpv's frame-ready flag and may run other work for this context.
        let flags = unsafe { (self.api.render_update)(self.context) };
        if !force && flags & RENDER_UPDATE_FRAME == 0 {
            return Ok(None);
        }
        let columns = i32::try_from(width).map_err(|_| "width overflow")?;
        let rows = i32::try_from(height).map_err(|_| "height overflow")?;
        let stride = (width as usize).checked_mul(4).ok_or("stride overflow")?;
        let length = stride
            .checked_mul(height as usize)
            .ok_or("frame size overflow")?;
        // render.h asks for a 64-byte aligned pointer and stride. The buffer has to be a
        // Vec<u8> for RgbaImage, which Windows' allocator aligns only to 16 bytes. An
        // aligned buffer would need a copy into that Vec, so alignment is not met here.
        // The stride is width * 4, so it is a multiple of 64 only when width is a
        // multiple of 16. mpv copies the frame internally when it is misaligned: this
        // costs speed, not correctness.
        let mut buffer = vec![0u8; length];
        let mut size = [columns, rows];
        let mut stride_bytes = stride;
        // Do not let mpv block the UI thread until the frame is due.
        let mut block: c_int = 0;
        let mut params = [
            Param {
                kind: PARAM_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            Param {
                kind: PARAM_SW_FORMAT,
                data: c"bgr0".as_ptr().cast_mut().cast(),
            },
            Param {
                kind: PARAM_SW_STRIDE,
                data: ptr::from_mut(&mut stride_bytes).cast(),
            },
            Param {
                kind: PARAM_SW_POINTER,
                data: buffer.as_mut_ptr().cast(),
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
        // SAFETY: `buffer` holds stride * height bytes and is not touched until the
        // synchronous call returns; size, format, stride and block live through the call too.
        self.api.check(
            unsafe { (self.api.render)(self.context, params.as_mut_ptr()) },
            "render video",
        )?;
        // "bgr0" leaves the padding byte undefined. GPUI reads BGRA, so make it opaque.
        for pixel in buffer.as_chunks_mut::<4>().0 {
            pixel[3] = u8::MAX;
        }
        Ok(Some(buffer))
    }

    /// Detaches the render callback and frees the render context. Safe to call more than once.
    pub fn teardown(&mut self) {
        if !self.context.is_null() {
            // SAFETY: the callback box remains alive through context destruction;
            // render_free stops its callbacks before the box is dropped.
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
                            // SAFETY: the string is valid until the next wait call.
                            let value = unsafe { CStr::from_ptr(text) }
                                .to_string_lossy()
                                .into_owned();
                            emit(Event::Decoder(value));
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
        self.teardown();
        // SAFETY: the handle came from mpv_create; mpv_terminate_destroy waits for
        // mpv threads before the callback boxes and loaded library are dropped.
        unsafe {
            (self.api.wakeup)(self.handle, None, ptr::null_mut());
            (self.api.destroy)(self.handle);
        }
    }
}

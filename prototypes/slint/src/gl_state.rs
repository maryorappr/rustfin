//! Save the OpenGL state Slint has set before libmpv renders into its back buffer.
use slint::GraphicsAPI;
use std::ffi::{CStr, c_void};

// GL enums from glcorearb.h. glGet* function signatures use the platform's
// OpenGL calling convention (system on Windows x64).
const VIEWPORT: u32 = 0x0BA2;
const SCISSOR_BOX: u32 = 0x0C10;
const COLOR_CLEAR_VALUE: u32 = 0x0C22;
const BLEND_SRC_RGB: u32 = 0x80C9;
const BLEND_DST_RGB: u32 = 0x80C8;
const BLEND_SRC_ALPHA: u32 = 0x80CB;
const BLEND_DST_ALPHA: u32 = 0x80CA;
const SCISSOR_TEST: u32 = 0x0C11;
const DITHER: u32 = 0x0BD0;
const FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const TEXTURE_BINDING_2D: u32 = 0x8069;
const ARRAY_BUFFER_BINDING: u32 = 0x8894;
const CURRENT_PROGRAM: u32 = 0x8B8D;
const VERTEX_ARRAY_BINDING: u32 = 0x85B5;
const ACTIVE_TEXTURE: u32 = 0x84E0;
const BLEND: u32 = 0x0BE2;
const TEXTURE0: u32 = 0x84C0;
const PIXEL_UNPACK_BUFFER: u32 = 0x88EC;
const PIXEL_UNPACK_BUFFER_BINDING: u32 = 0x88EF;
// UNPACK_ALIGNMENT, UNPACK_ROW_LENGTH, UNPACK_SKIP_ROWS, UNPACK_SKIP_PIXELS.
const UNPACK: [u32; 4] = [0x0CF5, 0x0CF2, 0x0CF3, 0x0CF4];
// FemtoVG samples from units 0 (image), 1 (glyphs) and 2 (clip mask).
const TEXTURE_UNITS: usize = 3;

type GetInt = unsafe extern "system" fn(u32, *mut i32);
type GetFloat = unsafe extern "system" fn(u32, *mut f32);
type IsEnabled = unsafe extern "system" fn(u32) -> u8;
type SetFour = unsafe extern "system" fn(i32, i32, i32, i32);
type SetBlend = unsafe extern "system" fn(u32, u32, u32, u32);
type SetClear = unsafe extern "system" fn(f32, f32, f32, f32);
type SetCapability = unsafe extern "system" fn(u32);
type Bind = unsafe extern "system" fn(u32, u32);
type SetProgram = unsafe extern "system" fn(u32);
type SetArray = unsafe extern "system" fn(u32);
type SetPixelStore = unsafe extern "system" fn(u32, i32);

type Resolver<'a> = &'a dyn Fn(&CStr) -> *const c_void;

fn function<T: Copy>(resolver: Resolver<'_>, name: &CStr) -> Result<T, String> {
    let pointer = resolver(name);
    if pointer.is_null() {
        return Err(format!(
            "OpenGL function {} unavailable",
            name.to_string_lossy()
        ));
    }
    // SAFETY: the caller selects the matching ABI signature for each GL name.
    Ok(unsafe { std::mem::transmute_copy(&pointer) })
}

/// GL entry points, resolved once per context and dropped at its teardown.
pub struct Functions {
    get_int: GetInt,
    get_float: GetFloat,
    is_enabled: IsEnabled,
    viewport: SetFour,
    scissor: SetFour,
    blend: SetBlend,
    clear: SetClear,
    enable: SetCapability,
    disable: SetCapability,
    bind_fbo: Bind,
    bind_texture: Bind,
    bind_buffer: Bind,
    program: SetProgram,
    vertex_array: SetArray,
    active_texture: SetCapability,
    pixel_store: SetPixelStore,
}

/// Restores on drop the state that Slint relies on and mpv may change. The blend
/// equation is left out: mpv never loads glBlendEquation, so it cannot change it.
pub struct Saved<'a> {
    gl: &'a Functions,
    viewport: [i32; 4],
    scissor: [i32; 4],
    blend: [i32; 4],
    clear: [f32; 4],
    framebuffer: i32,
    textures: [i32; TEXTURE_UNITS],
    unpack: [i32; UNPACK.len()],
    unpack_buffer: i32,
    buffer: i32,
    program: i32,
    vertex_array: i32,
    active_texture: i32,
    scissor_enabled: bool,
    dither_enabled: bool,
    blend_enabled: bool,
}

impl Functions {
    pub fn load(api: &GraphicsAPI) -> Result<Self, String> {
        let GraphicsAPI::NativeOpenGL { get_proc_address } = api else {
            return Err("OpenGL required".into());
        };
        let r = *get_proc_address;
        Ok(Self {
            get_int: function(r, c"glGetIntegerv")?,
            get_float: function(r, c"glGetFloatv")?,
            is_enabled: function(r, c"glIsEnabled")?,
            viewport: function(r, c"glViewport")?,
            scissor: function(r, c"glScissor")?,
            blend: function(r, c"glBlendFuncSeparate")?,
            clear: function(r, c"glClearColor")?,
            enable: function(r, c"glEnable")?,
            disable: function(r, c"glDisable")?,
            bind_fbo: function(r, c"glBindFramebuffer")?,
            bind_texture: function(r, c"glBindTexture")?,
            bind_buffer: function(r, c"glBindBuffer")?,
            program: function(r, c"glUseProgram")?,
            vertex_array: function(r, c"glBindVertexArray")?,
            active_texture: function(r, c"glActiveTexture")?,
            pixel_store: function(r, c"glPixelStorei")?,
        })
    }
}

impl<'a> Saved<'a> {
    /// Call only with the context that `gl` was loaded from current.
    pub fn capture(gl: &'a Functions) -> Self {
        let mut saved = Self {
            gl,
            viewport: [0; 4],
            scissor: [0; 4],
            blend: [0; 4],
            clear: [0.0; 4],
            framebuffer: 0,
            textures: [0; TEXTURE_UNITS],
            unpack: [0; UNPACK.len()],
            unpack_buffer: 0,
            buffer: 0,
            program: 0,
            vertex_array: 0,
            active_texture: 0,
            scissor_enabled: false,
            dither_enabled: false,
            blend_enabled: false,
        };
        // SAFETY: Slint's GL context is current; all destinations have sufficient space.
        unsafe {
            (gl.get_int)(VIEWPORT, saved.viewport.as_mut_ptr());
            (gl.get_int)(SCISSOR_BOX, saved.scissor.as_mut_ptr());
            for (index, kind) in [
                BLEND_SRC_RGB,
                BLEND_DST_RGB,
                BLEND_SRC_ALPHA,
                BLEND_DST_ALPHA,
            ]
            .into_iter()
            .enumerate()
            {
                (gl.get_int)(kind, &mut saved.blend[index]);
            }
            (gl.get_float)(COLOR_CLEAR_VALUE, saved.clear.as_mut_ptr());
            for (kind, destination) in [
                (FRAMEBUFFER_BINDING, &mut saved.framebuffer),
                (PIXEL_UNPACK_BUFFER_BINDING, &mut saved.unpack_buffer),
                (ARRAY_BUFFER_BINDING, &mut saved.buffer),
                (CURRENT_PROGRAM, &mut saved.program),
                (VERTEX_ARRAY_BINDING, &mut saved.vertex_array),
                (ACTIVE_TEXTURE, &mut saved.active_texture),
            ] {
                (gl.get_int)(kind, destination);
            }
            for (kind, value) in UNPACK.into_iter().zip(&mut saved.unpack) {
                (gl.get_int)(kind, value);
            }
            for (unit, texture) in (TEXTURE0..).zip(&mut saved.textures) {
                (gl.active_texture)(unit);
                (gl.get_int)(TEXTURE_BINDING_2D, texture);
            }
            (gl.active_texture)(saved.active_texture as u32);
            saved.scissor_enabled = (gl.is_enabled)(SCISSOR_TEST) != 0;
            saved.dither_enabled = (gl.is_enabled)(DITHER) != 0;
            saved.blend_enabled = (gl.is_enabled)(BLEND) != 0;
        }
        saved
    }
}

impl Drop for Saved<'_> {
    fn drop(&mut self) {
        let gl = self.gl;
        // SAFETY: the guard only lives inside Slint's notifier, with the GL
        // context current; all saved object names still belong to that context.
        unsafe {
            (gl.bind_fbo)(0x8D40, self.framebuffer as u32);
            (gl.viewport)(
                self.viewport[0],
                self.viewport[1],
                self.viewport[2],
                self.viewport[3],
            );
            (gl.scissor)(
                self.scissor[0],
                self.scissor[1],
                self.scissor[2],
                self.scissor[3],
            );
            (gl.blend)(
                self.blend[0] as u32,
                self.blend[1] as u32,
                self.blend[2] as u32,
                self.blend[3] as u32,
            );
            (gl.clear)(self.clear[0], self.clear[1], self.clear[2], self.clear[3]);
            for (kind, value) in UNPACK.into_iter().zip(self.unpack) {
                (gl.pixel_store)(kind, value);
            }
            (gl.bind_buffer)(PIXEL_UNPACK_BUFFER, self.unpack_buffer as u32);
            for (unit, texture) in (TEXTURE0..).zip(self.textures) {
                (gl.active_texture)(unit);
                (gl.bind_texture)(0x0DE1, texture as u32);
            }
            // The originally active unit goes last, after the other units.
            (gl.active_texture)(self.active_texture as u32);
            (gl.vertex_array)(self.vertex_array as u32);
            (gl.bind_buffer)(0x8892, self.buffer as u32);
            (gl.program)(self.program as u32);
            for (kind, enabled) in [
                (SCISSOR_TEST, self.scissor_enabled),
                (DITHER, self.dither_enabled),
                (BLEND, self.blend_enabled),
            ] {
                if enabled {
                    (gl.enable)(kind);
                } else {
                    (gl.disable)(kind);
                }
            }
        }
    }
}

//! Your real room, filmed by the HMD's cameras. The menu floats in front of it.

use openxr as xr;
use openxr::sys;
use openxr::sys::Handle;

pub struct Room {
    layer: sys::CompositionLayerPassthroughFB,
    // The room disappears when these two are dropped.
    _picture: xr::PassthroughLayerFB,
    _cameras: xr::Passthrough,
}

impl Room {
    pub fn new(session: &xr::Session<xr::OpenGlEs>) -> xr::Result<Room> {
        let running = xr::PassthroughFlagsFB::IS_RUNNING_AT_CREATION;
        let cameras = session.create_passthrough(running)?;
        let picture = session.create_passthrough_layer(
            &cameras,
            running,
            xr::PassthroughLayerPurposeFB::RECONSTRUCTION,
        )?;
        Ok(Room {
            layer: sys::CompositionLayerPassthroughFB {
                ty: sys::CompositionLayerPassthroughFB::TYPE,
                next: std::ptr::null(),
                flags: xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA,
                space: sys::Space::NULL,
                layer_handle: picture.as_raw(),
            },
            _picture: picture,
            _cameras: cameras,
        })
    }

    /// The openxr crate has no safe type for this layer yet. Every layer starts like the base one.
    pub fn layer(&self) -> &xr::CompositionLayerBase<'_, xr::OpenGlEs> {
        unsafe { &*(&raw const self.layer).cast() }
    }
}

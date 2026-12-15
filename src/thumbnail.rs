//! Optional thumbnails. The full export and every verification use the normal
//! full decoder, never an approximate preview. No persistent COM apartment.
use crate::{Header, Pixels, check};
use image::{DynamicImage, ImageBuffer, metadata::Orientation};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbnailPath {
    WindowsJpeg,
    ScaledWebP,
    FullDecode,
}
pub struct Thumbnail {
    pub pixels: Pixels,
    pub method: ThumbnailPath,
    pub decoder_size: (u32, u32),
}

pub(crate) fn quick(
    data: &mut [u8],
    h: Header,
    edge: u32,
    cancel: &AtomicBool,
) -> Result<Option<Thumbnail>, String> {
    check(cancel)?;
    let longest = h.width.max(h.height);
    if longest <= edge {
        return Ok(None);
    }
    let scale = |v: u32| ((v * edge + longest / 2) / longest).max(1);
    let (mut w, mut height) = (scale(h.width), scale(h.height));
    let orientation = Orientation::from_exif(h.orientation).ok_or("Invalid orientation.")?;
    if (5..=8).contains(&h.orientation) {
        std::mem::swap(&mut w, &mut height)
    }
    let maybe = match h.format {
        crate::Format::Jpg => jpeg(data, w, height).map(|v| (v, ThumbnailPath::WindowsJpeg)),
        crate::Format::WebP => webp(crate::input::riff(data)?, w, height, h.alpha_channel)
            .map(|v| (v, ThumbnailPath::ScaledWebP)),
        _ => None,
    };
    let Some((mut image, method)) = maybe else {
        return Ok(None);
    };
    check(cancel)?;
    let decoder_size = (image.width(), image.height());
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    let alpha = image.color().has_alpha();
    let data = if alpha {
        image.into_rgba8().into_raw()
    } else {
        image.into_rgb8().into_raw()
    };
    let mut pixels = Pixels::packed(width, height, alpha, data);
    if pixels.edge() > edge {
        pixels = pixels.resized(scale(h.width), scale(h.height), None)?
    }
    check(cancel)?;
    Ok(Some(Thumbnail {
        pixels,
        method,
        decoder_size,
    }))
}

fn webp(data: &[u8], w: u32, h: u32, alpha: bool) -> Option<DynamicImage> {
    use libwebp_sys as wp;
    let channels = if alpha { 4 } else { 3 };
    let mut raw = vec![0; (channels * w * h) as usize];
    // SAFETY: the decoder owns its scratch buffers and writes into our bounded
    // packed RGB(A) slice. Both the input and output live through WebPDecode.
    unsafe {
        let mut conf = std::mem::MaybeUninit::uninit();
        if wp::WebPInitDecoderConfigInternal(conf.as_mut_ptr(), wp::WEBP_DECODER_ABI_VERSION as i32)
            == 0
        {
            return None;
        }
        let mut conf = conf.assume_init();
        conf.options.use_scaling = 1;
        conf.options.scaled_width = w as i32;
        conf.options.scaled_height = h as i32;
        conf.output.colorspace = if alpha {
            wp::WEBP_CSP_MODE::MODE_RGBA
        } else {
            wp::WEBP_CSP_MODE::MODE_RGB
        };
        conf.output.is_external_memory = 1;
        conf.output.u.RGBA = wp::WebPRGBABuffer {
            rgba: raw.as_mut_ptr(),
            stride: (channels * w) as i32,
            size: raw.len(),
        };
        let status = wp::WebPDecode(data.as_ptr(), data.len(), &mut conf);
        let ok = status == wp::VP8StatusCode::VP8_STATUS_OK
            && conf.output.width == w as i32
            && conf.output.height == h as i32;
        wp::WebPFreeDecBuffer(&mut conf.output);
        if !ok {
            return None;
        }
    }
    Some(if alpha {
        DynamicImage::ImageRgba8(ImageBuffer::from_raw(w, h, raw)?)
    } else {
        DynamicImage::ImageRgb8(ImageBuffer::from_raw(w, h, raw)?)
    })
}

fn jpeg(data: &mut [u8], mut w: u32, mut h: u32) -> Option<DynamicImage> {
    use std::ptr::{null, null_mut};
    use winapi::{
        Interface,
        shared::{guiddef::GUID, winerror::RPC_E_CHANGED_MODE, wtypesbase::CLSCTX_INPROC_SERVER},
        um::{
            combaseapi::{CoCreateInstance, CoInitializeEx, CoUninitialize},
            unknwnbase::IUnknown,
            wincodec::*,
        },
    };
    struct Apartment(bool);
    impl Drop for Apartment {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: paired with one successful CoInitializeEx on this thread.
                unsafe { CoUninitialize() }
            }
        }
    }
    struct Com<T: Interface>(*mut T);
    impl<T: Interface> Drop for Com<T> {
        fn drop(&mut self) {
            // SAFETY: the first COM vtable entries are always IUnknown's.
            // Each successful out-parameter grants one reference.
            if !self.0.is_null() {
                unsafe {
                    (*self.0.cast::<IUnknown>()).Release();
                }
            }
        }
    }
    impl<T: Interface> Com<T> {
        fn out(f: impl FnOnce(*mut *mut T) -> i32) -> Option<Self> {
            let mut value = Self(null_mut());
            let status = f(&mut value.0);
            (status >= 0 && !value.0.is_null()).then_some(value)
        }
        fn create(clsid: &GUID) -> Option<Self> {
            // SAFETY: class and requested interface IDs are valid. Only the
            // Windows imaging factory and built-in JPEG decoder are requested.
            Self::out(|p| unsafe {
                CoCreateInstance(
                    clsid,
                    null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &T::uuidof(),
                    p.cast(),
                )
            })
        }
    }
    // SAFETY: all objects are local and released in reverse order before the
    // apartment and mutable byte slice go away. The frame is bounded upstream.
    unsafe {
        let hr = CoInitializeEx(null_mut(), 0);
        if hr < 0 && hr != RPC_E_CHANGED_MODE {
            return None;
        }
        let _com = Apartment(hr >= 0);
        let factory = Com::<IWICImagingFactory>::create(&CLSID_WICImagingFactory)?;
        let stream = Com::<IWICStream>::out(|p| (*factory.0).CreateStream(p))?;
        if (*stream.0).InitializeFromMemory(data.as_mut_ptr(), data.len().try_into().ok()?) < 0 {
            return None;
        }
        let decoder = Com::<IWICBitmapDecoder>::create(&CLSID_WICJpegDecoder)?;
        if (*decoder.0).Initialize(stream.0.cast(), WICDecodeMetadataCacheOnDemand) < 0 {
            return None;
        }
        let frame = Com::<IWICBitmapFrameDecode>::out(|p| (*decoder.0).GetFrame(0, p))?;
        let transform = Com::<IWICBitmapSourceTransform>::out(|p| {
            (*frame.0).QueryInterface(&IWICBitmapSourceTransform::uuidof(), p.cast())
        })?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        if (*transform.0).GetClosestSize(&mut w, &mut h) < 0
            || w == 0
            || h == 0
            || w.max(h) > 2048
            || (*transform.0).GetClosestPixelFormat(&mut fmt) < 0
            || !winapi::shared::guiddef::IsEqualGUID(&fmt, &GUID_WICPixelFormat24bppBGR)
        {
            return None;
        }
        let stride = w * 3;
        let mut raw = vec![0; (stride * h) as usize];
        if (*transform.0).CopyPixels(
            null(),
            w,
            h,
            &fmt,
            WICBitmapTransformRotate0,
            stride,
            raw.len() as u32,
            raw.as_mut_ptr(),
        ) < 0
        {
            return None;
        }
        for pixel in raw.as_chunks_mut::<3>().0 {
            pixel.swap(0, 2)
        }
        Some(DynamicImage::ImageRgb8(ImageBuffer::from_raw(w, h, raw)?))
    }
}

use std::io::Read;
use std::os::unix::net::UnixStream;

use glycin_utils::{
    Frame, FrameRequest, ImageDetails, InitializationDetails, LoaderImplementation, MemoryFormat,
    ProcessError, SharedMemory,
};

use crate::codec::{CslImage, decode_csl};

#[derive(Default)]
pub struct CslGlycinLoader {
    image: Option<CslImage>,
}

impl LoaderImplementation for CslGlycinLoader {
    fn init(
        mut stream: UnixStream,
        _mime_type: String,
        _details: InitializationDetails,
    ) -> Result<(Self, ImageDetails), ProcessError> {
        let mut payload = Vec::new();
        stream
            .read_to_end(&mut payload)
            .map_err(|err| ProcessError::expected(&err))?;

        let image = decode_payload(&payload)?;

        let mut image_info = ImageDetails::new(u32::from(image.width), u32::from(image.height));
        image_info.info_format_name = Some(String::from("CHISEL .csl"));
        image_info.transformation_ignore_exif = true;

        Ok((Self { image: Some(image) }, image_info))
    }

    fn frame(&mut self, _frame_request: FrameRequest) -> Result<Frame, ProcessError> {
        let image = self.image.take().ok_or(ProcessError::NoMoreFrames)?;
        csl_image_to_frame(image)
    }
}

fn decode_payload(payload: &[u8]) -> Result<CslImage, ProcessError> {
    decode_csl(payload).map_err(|err| ProcessError::expected(&err))
}

fn csl_image_to_frame(image: CslImage) -> Result<Frame, ProcessError> {
    let size =
        u64::try_from(image.pixels.len()).map_err(|_| ProcessError::ConversionTooLargerError)?;
    let mut memory = SharedMemory::new(size).map_err(|err| ProcessError::expected(&err))?;
    memory.as_mut().copy_from_slice(&image.pixels);
    let texture = memory.into_binary_data();

    let mut frame = Frame::new(
        u32::from(image.width),
        u32::from(image.height),
        MemoryFormat::R8g8b8a8,
        texture,
    )
    .map_err(|err| ProcessError::expected(&err))?;

    frame.details.info_bit_depth = Some(8);
    frame.details.info_alpha_channel = Some(true);

    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_stream() -> Vec<u8> {
        vec![
            b'C', b'S', b'L', 0x11, // header
            0x01, 0x00, 0x01, 0x00, // width=1, height=1
            0xFE, 12, 34, 56, 200, // one RGBA pixel
        ]
    }

    #[test]
    fn decode_payload_ok() {
        let image = decode_payload(&tiny_stream()).expect("decode should succeed");
        assert_eq!(image.width, 1);
        assert_eq!(image.height, 1);
        assert_eq!(image.pixels, vec![12, 34, 56, 200]);
    }

    #[test]
    fn decode_payload_invalid_is_expected_error() {
        let err = decode_payload(b"not-csl").expect_err("invalid data should fail");
        assert!(matches!(err, ProcessError::ExpectedError { .. }));
    }

    #[test]
    fn csl_image_to_frame_packs_rgba_texture() {
        let image = decode_payload(&tiny_stream()).expect("decode should succeed");
        let frame = csl_image_to_frame(image).expect("frame conversion should succeed");

        assert_eq!(frame.width, 1);
        assert_eq!(frame.height, 1);
        assert_eq!(frame.memory_format, MemoryFormat::R8g8b8a8);
        assert_eq!(frame.details.info_bit_depth, Some(8));
        assert_eq!(frame.details.info_alpha_channel, Some(true));

        let texture = frame.texture.get().expect("memfd should be readable");
        assert_eq!(texture.as_ref(), [12, 34, 56, 200]);
    }
}

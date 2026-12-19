use anyhow::{Context, Result};
use ffmpeg_next::{self as ffmpeg, Rational, codec, format::context::Output};

/// A save may outlive the encoder that produced its packets.
pub(super) struct ReplayParameters {
    codec: codec::Parameters,
    frame_rate: Rational,
    pub time_base: Rational,
}

impl ReplayParameters {
    pub(super) fn from_encoder(encoder: &codec::Context, time_base: Rational) -> Result<Self> {
        let mut codec = codec::Parameters::new();
        // ffmpeg-next's From and Clone ignore errors while copying codec extradata.
        #[expect(unsafe_code)]
        let result = unsafe {
            let dst = codec.as_mut_ptr();
            anyhow::ensure!(!dst.is_null(), "Failed to allocate replay parameters");
            let src = encoder.as_ptr();
            anyhow::ensure!(!src.is_null(), "Missing replay encoder context");
            ffmpeg_sys_next::avcodec_parameters_from_context(dst, src)
        };
        anyhow::ensure!(
            result >= 0,
            "Failed to export replay parameters: {}",
            ffmpeg::Error::from(result)
        );
        Ok(Self {
            codec,
            frame_rate: encoder.frame_rate(),
            time_base,
        })
    }

    fn copy_to(&self, destination: &mut codec::Parameters) -> Result<()> {
        // Only a fresh snapshot or a new muxer stream can be the destination.
        #[expect(unsafe_code)]
        let result = unsafe {
            let dst = destination.as_mut_ptr();
            anyhow::ensure!(!dst.is_null(), "Failed to allocate replay parameters");
            ffmpeg_sys_next::avcodec_parameters_copy(dst, self.codec.as_ptr())
        };
        anyhow::ensure!(
            result >= 0,
            "Failed to copy replay parameters: {}",
            ffmpeg::Error::from(result)
        );
        Ok(())
    }

    pub(super) fn snapshot(&self) -> Result<Self> {
        let mut codec = codec::Parameters::new();
        self.copy_to(&mut codec)?;
        Ok(Self {
            codec,
            frame_rate: self.frame_rate,
            time_base: self.time_base,
        })
    }

    pub(super) fn add_stream(&self, context: &mut Output) -> Result<usize> {
        let mut stream = context
            .add_stream(ffmpeg::encoder::find(self.codec.id()))
            .context("Failed to add replay video stream")?;
        self.copy_to(&mut stream.parameters())?;
        stream.set_time_base(self.time_base);
        stream.set_avg_frame_rate(self.frame_rate);
        Ok(stream.index())
    }
}

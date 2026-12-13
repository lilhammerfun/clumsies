//! HawDB's host codec. Use the same Zstd implementation as retained sources.
//! Fix a small window for the disposable graph, cap foreign workspace, and
//! hold checkpoint permits until the native contexts have been released.
use hawdb::{
    RuntimeMemoryPermit,
    compression::{
        CheckpointWorkContext, CodecProgress, CompressionBackend, CompressionDecoder,
        CompressionEncoder, DecoderState, EncodeOperation, EncoderState, FrameHeader,
        install_compression_backend,
    },
};
use std::{
    io,
    sync::{Arc, OnceLock},
};
use zstd::zstd_safe::{
    self, CCtx, CParameter, DCtx, DParameter, InBuffer, OutBuffer, ResetDirective,
    zstd_sys::ZSTD_EndDirective,
};

const MIB: usize = 1024 * 1024;
const ENCODE: usize = 32 * MIB;
const DECODE: usize = 12 * MIB;
type Permit = Option<Box<dyn RuntimeMemoryPermit>>;

pub(in crate::personal) fn install() -> io::Result<()> {
    static READY: OnceLock<bool> = OnceLock::new();
    if *READY.get_or_init(|| install_compression_backend(Arc::new(Backend)).is_ok()) {
        Ok(())
    } else {
        Err(io::Error::other("cannot initialize graph compression"))
    }
}

#[derive(Debug)]
struct Backend;
struct Encoder {
    inner: CCtx<'static>,
    _permit: Permit,
}
struct Decoder {
    inner: DCtx<'static>,
    _permit: Permit,
}

fn reserve(work: Option<&CheckpointWorkContext>, bytes: usize) -> io::Result<Permit> {
    match work {
        Some(work) => work.reserve_memory(bytes).map_err(io::Error::other),
        None => Ok(None),
    }
}
fn zstd_error(code: usize) -> io::Error {
    io::Error::other(zstd_safe::get_error_name(code))
}

impl CompressionBackend for Backend {
    fn encoder(
        &self,
        level: i32,
        work: Option<&CheckpointWorkContext>,
    ) -> io::Result<EncoderState> {
        let permit = reserve(work, ENCODE)?;
        let mut inner = CCtx::try_create().ok_or_else(|| io::Error::other("no encoder memory"))?;
        inner.init(level.clamp(1, 5)).map_err(zstd_error)?;
        inner
            .set_parameter(CParameter::WindowLog(21))
            .map_err(zstd_error)?;
        EncoderState::new(
            Encoder {
                inner,
                _permit: permit,
            },
            work,
        )
    }
    fn decoder(&self, work: Option<&CheckpointWorkContext>) -> io::Result<DecoderState> {
        let permit = reserve(work, DECODE)?;
        let mut inner = DCtx::try_create().ok_or_else(|| io::Error::other("no decoder memory"))?;
        inner.init().map_err(zstd_error)?;
        inner
            .set_parameter(DParameter::WindowLogMax(23))
            .map_err(zstd_error)?;
        DecoderState::new(
            Decoder {
                inner,
                _permit: permit,
            },
            work,
        )
    }
    fn encoder_workspace_bytes(&self, _: i32) -> io::Result<usize> {
        Ok(ENCODE + size_of::<Encoder>())
    }
    fn decoder_context_bytes(&self) -> io::Result<usize> {
        Ok(DECODE + size_of::<Decoder>())
    }
    fn decoder_buffer_bytes(&self, header: &FrameHeader) -> io::Result<usize> {
        if header.window_bytes > (8 * MIB) as u64 {
            return Err(io::Error::other("graph codec window exceeds 8 MiB"));
        }
        // Already reserved the entire bounded window together with the context.
        Ok(0)
    }
    fn compress_bound(&self, len: usize) -> io::Result<usize> {
        Ok(zstd_safe::compress_bound(len))
    }
}
impl CompressionEncoder for Encoder {
    fn set_pledged_src_size(&mut self, bytes: u64) -> io::Result<()> {
        self.inner
            .set_pledged_src_size(Some(bytes))
            .map_err(zstd_error)?;
        Ok(())
    }
    fn step(
        &mut self,
        input: &[u8],
        output: &mut [u8],
        op: EncodeOperation,
    ) -> io::Result<CodecProgress> {
        let directive = match op {
            EncodeOperation::Continue => ZSTD_EndDirective::ZSTD_e_continue,
            EncodeOperation::Flush => ZSTD_EndDirective::ZSTD_e_flush,
            EncodeOperation::Finish => ZSTD_EndDirective::ZSTD_e_end,
        };
        let mut reader = InBuffer::around(input);
        let mut writer = OutBuffer::around(output);
        let remaining = self
            .inner
            .compress_stream2(&mut writer, &mut reader, directive)
            .map_err(zstd_error)?;
        Ok(CodecProgress {
            consumed: reader.pos(),
            produced: writer.pos(),
            remaining,
        })
    }
    fn close(self: Box<Self>) -> io::Result<()> {
        drop(self);
        Ok(())
    }
}
impl CompressionDecoder for Decoder {
    fn reset(&mut self) -> io::Result<()> {
        self.inner
            .reset(ResetDirective::SessionOnly)
            .map_err(zstd_error)?;
        Ok(())
    }
    fn retained_bytes(&self) -> usize {
        self.inner.sizeof()
    }
    fn step(&mut self, input: &[u8], output: &mut [u8]) -> io::Result<CodecProgress> {
        let mut reader = InBuffer::around(input);
        let mut writer = OutBuffer::around(output);
        let remaining = self
            .inner
            .decompress_stream(&mut writer, &mut reader)
            .map_err(zstd_error)?;
        Ok(CodecProgress {
            consumed: reader.pos(),
            produced: writer.pos(),
            remaining,
        })
    }
}

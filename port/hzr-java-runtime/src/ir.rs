//! Keep static analysis and interpreted callbacks on the same instruction boundaries.
pub use hzr_bytecode::flow::{Body, Op};
use hzr_bytecode::classfile::{Code, Handler};

pub fn decode(src: &Code, handlers: &[Handler]) -> super::Result<Body> {
    hzr_bytecode::flow::decode(src, handlers).map_err(super::Error::new)
}

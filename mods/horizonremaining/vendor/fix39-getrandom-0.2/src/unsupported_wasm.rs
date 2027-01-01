use crate::Error;
use core::mem::MaybeUninit;

pub fn getrandom_inner(_dest: &mut [MaybeUninit<u8>]) -> Result<(), Error> {
    Err(Error::UNSUPPORTED)
}

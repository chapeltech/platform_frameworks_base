//! Actual shared owned StageMachine and private native facade, not an issuer.
//! Both JNI process roles use this single implementation only by explicit opt-in.
#![cfg(feature = "experimental-presentations")]
#![allow(missing_docs, reason = "The private FFI records mirror the contracts in the accompanying C headers.")]

pub mod ffi;
mod owned;

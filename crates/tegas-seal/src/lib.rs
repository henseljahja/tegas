//! Sealed files and signatures. `spec/SEAL.md` is the authority.
//!
//! Every signature is a **preview**. Do not use it for real sign-offs.
//!
//! This crate reads no files, network, clock or environment, and makes no
//! random numbers. The caller gives bytes, times, random bytes, the trusted
//! list, the provider keys and the PDF engine (`Renderer`).
//!
//! The steps: `seal`, then `prepare_signature` and `complete_signature` for the
//! author and each signer, `merge`, `finalize_plan`, and `verify`.

#![forbid(unsafe_code)]

mod bytes;
mod cms;
mod container;
mod der;
mod engine;
mod error;
mod form;
mod keys;
mod overview;
mod pdf;
mod sign;
mod signature;
mod statement;
pub mod time;
mod token;
mod trust;
mod verify;
mod zip;

pub use cms::Trust;
pub use container::{Attachment, Container, MAX_FILES, MAX_SEALED, MAX_SIGNATURES};
pub use engine::{PageLine, RenderInput, Renderer, SignaturePage};
pub use error::{Code, Outcome, Problem, CODES};
pub use keys::{
    discovery_address, read_discovery, Discovery, Key, KeyList, KeyListOrigin, KeySource, Observed,
    PublicKey, KEY_MARGIN,
};
pub use overview::{State, Status};
pub use pdf::{PdfSignature, PdfSignatureKind, RootUse, Roots, MAX_FINAL};
pub use sign::{
    add_timestamp, complete_held_signature, complete_signature, finalize_plan, merge,
    prepare_held_signature, prepare_signature, seal, signature_file_name, status, Completed,
    FinalizePlan, LoginRequest, Merged, PendingSignature, Prepared, Randomness, SealInput,
    SignRequest,
};
pub use signature::{login_nonce, pae, stamped_hash, Decision, Record, Role, PAYLOAD_TYPE};
pub use statement::{FileEntry, Person, Statement, VERSION};
pub use token::{Algorithm, Login, CLOCK_MARGIN};
pub use trust::{
    company_file_address, CompanyFile, Entry, ProviderKind, Source, TrustedList, GOOGLE,
    PUBLIC_MAIL_DOMAINS,
};
pub use verify::{verify, PersonReport, Report, SealedReport, UnconfirmedReport, VerifyOptions};

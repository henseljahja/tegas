//! The codes of `spec/SEAL.md` section 13.

use std::fmt;
use tegas_core::value::is_forbidden;

/// What a code does to the result of `verify`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Exit code 1.
    Failed,
    /// Exit code 3.
    NotChecked,
    /// A command or a list was refused. `verify` never reports it.
    Refused,
    /// A signer is told, and may go on. `verify` never reports it.
    Warning,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Failed => "failed",
            Outcome::NotChecked => "not-checked",
            Outcome::Refused => "refused",
            Outcome::Warning => "warning",
        }
    }
}

macro_rules! codes {
    ($($code:ident $name:literal $outcome:ident $about:literal;)+) => {
        /// A stable code. Its meaning never changes.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Code { $(#[doc = $about] $code),+ }

        /// All codes in order: name, outcome and meaning.
        pub const CODES: &[(Code, &str, Outcome, &str)] =
            &[$((Code::$code, $name, Outcome::$outcome, $about)),+];

        impl Code {
            /// Such as `S1001`.
            pub fn id(self) -> &'static str {
                match self { $(Code::$code => stringify!($code)),+ }
            }

            pub fn name(self) -> &'static str {
                match self { $(Code::$code => $name),+ }
            }

            pub fn outcome(self) -> Outcome {
                match self { $(Code::$code => Outcome::$outcome),+ }
            }
        }
    };
}

codes! {
    S1001 "too-big" Failed "A limit of section 14 is passed";
    S1002 "not-a-sealed-file" Failed "The file is cut off or is not a sealed file";
    S1003 "zip-header" Failed "A zip header has a value that is not allowed, or two headers disagree";
    S1004 "zip-extra-bytes" Failed "Bytes in the zip belong to no file";
    S1005 "zip-name" Failed "A file name that is not allowed";
    S1006 "zip-name-repeated" Failed "Two files have the same name, or differ only by case";
    S1007 "zip-order" Failed "The files are not in the fixed order";
    S1008 "zip-checksum" Failed "A CRC-32 is wrong";
    S1009 "file-missing" Failed "A file that every sealed file needs is not there";
    S1010 "file-not-listed" Failed "A file is not in the statement";
    S1011 "file-changed" Failed "A file is missing or differs from the statement";
    S2001 "statement-syntax" Failed "The statement is not in its one spelling";
    S2002 "statement-version" Failed "The statement version or its algorithms are not known";
    S2003 "statement-value" Failed "A member of the statement has a wrong value";
    S2004 "person-repeated" Failed "The same person is a signer twice";
    S2005 "statement-mismatch" Failed "The title, profile or theme differs from the document";
    S3001 "document-rules" Failed "The document has errors, or cannot be sealed as it is";
    S3002 "profile-wrong" Failed "A changed or made-up copy of a released profile, or a profile that cannot be read";
    S3003 "profile-newer" NotChecked "The profile is newer than this program";
    S3004 "theme-wrong" Failed "A changed or made-up copy of a released theme, or a theme that cannot be read";
    S3005 "theme-newer" NotChecked "The theme is newer than this program";
    S3006 "pdf-mismatch" Failed "The PDF was not made from this source";
    S3007 "pdf-not-checked" NotChecked "The PDF could not be made again, because the engine is not there or has another version";
    S3008 "engine-made-up" Failed "The engine version was never released";
    S3009 "render-failed" Failed "The engine could not make the PDF";
    S3010 "other-profile" Failed "The profile is not the one that was asked for";
    S3011 "other-author" Failed "The author is not the one that was expected";
    S4001 "signature-syntax" Failed "A signature file is not in its one spelling";
    S4002 "signature-name" Failed "The name of a signature file is not the hash of its bytes";
    S4003 "record-wrong" Failed "The signed record is not one that this version allows";
    S4004 "other-statement" Failed "The signature is for another statement";
    S4005 "signature-wrong" Failed "The Ed25519 signature is wrong";
    S4006 "nonce-mismatch" Failed "The login was not made for this signature";
    S4007 "person-not-named" Failed "The person who logged in is not named in the statement for this role";
    S4008 "timestamp-wrong" Failed "The time stamp is wrong or is not for this signature";
    S4009 "timestamp-not-confirmed" NotChecked "The time stamp does not lead to a trusted root";
    S4010 "author-missing" Failed "The author has not signed";
    S4011 "signer-missing" Failed "A required signer has not signed";
    S4012 "rejected" Failed "A signer rejected";
    S4013 "signed-and-rejected" Failed "One person both signed and rejected";
    S4014 "already-decided" Refused "This person already made a decision in this copy";
    S4015 "attachment-not-named" Warning "The document does not name an attachment that the signature covers";
    S5001 "token-syntax" Failed "The login token cannot be read";
    S5002 "token-algorithm" Failed "The login token uses an algorithm or header that is not allowed";
    S5003 "provider-not-trusted" Failed "No entry of the trusted list has this login provider";
    S5005 "domain-not-covered" Failed "No entry for this provider may vouch for this email domain";
    S5006 "registration-unknown" Failed "The login was made for an app that is not in the trusted list";
    S5007 "key-unknown" Failed "The key list does not have the key of this login";
    S5008 "other-organisation" Failed "The login is from another organisation";
    S5009 "key-type" Failed "The key does not fit the algorithm in the token";
    S5010 "token-signature" Failed "The provider's signature on the token is wrong";
    S5011 "key-time" Failed "The key was not seen in use at the time of the login";
    S5012 "token-time" Failed "The times in the token are wrong or in the future";
    S5013 "email-not-verified" Failed "The provider did not confirm the email";
    S5014 "email-not-managed" Failed "Email not confirmed by its domain";
    S5015 "other-person" Failed "The email or user ID is not the one in the statement";
    S5016 "email-missing" Failed "The token holds no email, and this kind of provider must send it";
    S6001 "company-file-wrong" Refused "The company file cannot be read or has a wrong value";
    S6002 "company-file-domain" Refused "The company file is for another domain than the one it came from";
    S6003 "public-mail-domain" Refused "Nobody can vouch for a public mail domain";
    S6004 "entry-conflict" Refused "The company file conflicts with an entry that is already there";
    S6005 "trusted-list-wrong" Refused "The trusted list cannot be read or has a wrong value";
    S6006 "key-list-wrong" Refused "The key list cannot be read or has a wrong value";
    S6007 "key-conflict" Refused "Two different keys have the same issuer and key ID";
    S6008 "provider-document" Refused "The answer of the login provider cannot be used";
    S6009 "fingerprint-mismatch" Refused "The company file does not have the confirmed fingerprint";
    S6010 "key-list-scope" Refused "A company's key list holds a key of a provider that is not only this company's";
    S6011 "root-certificate" Refused "A root certificate that you supplied cannot be used";
    S7001 "not-ready" Refused "The sealed file has a failure, so it cannot be finalized";
    S7002 "final-changed" Failed "The final PDF was not made from this sealed file, or was changed";
    S7003 "final-marker" Failed "The PDF was not made by finalize";
    S7004 "final-not-checked" NotChecked "The final PDF could not be made again, because the engine is not there or has another version, or document.pdf was not compared with its source";
    S7005 "changed-after-finalizing" NotChecked "Something was added after finalizing";
    S7006 "pdf-signature-not-allowed" Failed "The final PDF holds a PDF signature that is wrong or not allowed";
    S7007 "stamp-not-confirmed" NotChecked "A stamp or certified signature could not be confirmed";
    S8001 "different-statement" Refused "The copies are not of the same sealed document";
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Text for a message or a line of output. Control characters, line feeds and
/// the other hidden characters are escaped, so that text from a file cannot
/// write its own lines or change the terminal.
pub(crate) fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || is_forbidden(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// One thing that is wrong, or that could not be checked. Hidden characters in
/// its texts are escaped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub code: Code,
    /// The file inside the container.
    pub file: Option<String>,
    /// What is wrong and what to do.
    pub message: String,
}

impl Problem {
    pub fn new(code: Code, message: impl Into<String>) -> Problem {
        Problem {
            code,
            file: None,
            message: shown(&message.into()),
        }
    }

    pub fn at(mut self, file: impl Into<String>) -> Problem {
        self.file = Some(shown(&file.into()));
        self
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}: ", self.code.id(), self.code.name())?;
        if let Some(file) = &self.file {
            write!(f, "{}: ", shown(file))?;
        }
        f.write_str(&shown(&self.message))
    }
}

impl std::error::Error for Problem {}

pub type Result<T> = std::result::Result<T, Problem>;

/// Shorthand for a failure.
pub(crate) fn fail<T>(code: Code, message: impl Into<String>) -> Result<T> {
    Err(Problem::new(code, message))
}

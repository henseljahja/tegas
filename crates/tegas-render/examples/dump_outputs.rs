//! Writes each sample output to a folder, so that CI can compare the bytes of
//! different systems. See `scripts/pdf-bytes.sh`.

use std::path::PathBuf;

use tegas_render::{Attachments, SignaturePage, Stamp};

#[path = "../tests/common/cases.rs"]
mod cases;
#[path = "../tests/common/outputs.rs"]
mod outputs;

fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).expect("name a folder"));
    std::fs::create_dir_all(&dir).unwrap();
    let n = cases::SAMPLES.len();
    for index in 0..outputs::COUNT {
        let name = if index < n {
            format!("{}.pdf", cases::SAMPLES[index].0)
        } else if index < 2 * n {
            format!("{}.html", cases::SAMPLES[index - n].0)
        } else if index == 2 * n {
            "signature-page.pdf".into()
        } else if index == 2 * n + 1 {
            "maths-constructs.pdf".into()
        } else if index == 2 * n + 2 {
            "maths-nested.pdf".into()
        } else {
            "maths-too-tall.txt".into()
        };
        std::fs::write(dir.join(name), outputs::output(index).unwrap()).unwrap();
    }
}

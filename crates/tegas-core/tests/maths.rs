//! The maths subset (SPEC 7.9): every command, the limits, and no panic.

use proptest::prelude::*;
use tegas_core::math::{parse, Env, Node, MAX_CHARS, MAX_DEPTH, MAX_SIDE};

fn accept(source: &str) -> Vec<Node> {
    match parse(source, true) {
        Ok(nodes) => nodes,
        Err(e) => panic!("{source}: {} at {}", e.message, e.at),
    }
}

fn reject(source: &str, at: usize, says: &str) {
    let error = parse(source, true).expect_err(source);
    assert!(error.message.contains(says), "{source}: {}", error.message);
    assert_eq!(error.at, at, "{source}: {}", error.message);
}

#[test]
fn every_command_of_the_subset() {
    const NAMES: &str = "alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota \
        kappa lambda mu nu xi pi rho sigma tau upsilon phi varphi chi psi omega Gamma Delta Theta \
        Lambda Xi Pi Sigma Upsilon Phi Psi Omega cdot times div pm mp le ge ne approx equiv sim \
        propto to leftarrow Rightarrow Leftrightarrow mapsto infty partial nabla forall exists in \
        notin subset subseteq supset supseteq cup cap emptyset setminus land lor neg ldots cdots \
        circ angle perp parallel mid Vert sum prod int oint bigcup bigcap sin cos tan log ln exp \
        lim max min sup inf det gcd Pr quad qquad , ; { } % # _ & $";
    for name in NAMES.split_whitespace() {
        accept(&format!("x \\{name} y"));
    }
    for source in [
        "E = mc^2",
        "a-b+c*d/e<f>g(h)[i]|j|,k.l;m:n!o?",
        "3.14 + 100",
        "f'(x)",
        "y''^2_0",
        "{}^{14}C",
        "x_{i_j}^{2}",
        "x^\\alpha_1",
        "\\frac{1}{2}",
        "\\frac12",
        "\\binom{n}{k}",
        "\\sqrt{x}",
        "\\sqrt[3]{8}",
        "\\sqrt2",
        "\\operatorname{rank} A",
        "\\left( \\frac{a}{b} \\right]",
        "\\left\\{ x \\right.",
        "\\left. x \\right|",
        "\\left\\Vert x \\right\\Vert",
        "\\left\\langle x \\right\\rangle",
        "\\mathbb{R2} \\mathbb N \\mathcal{AB} \\mathbf{v1} \\mathrm{d}x",
        "\\text{if } x \\text{ café 100\\% \\{a\\}}",
        "\\hat{x}\\bar y\\vec{v}\\tilde n\\dot q\\ddot q\\overline{AB}\\underline{x+y}",
        "\\begin{matrix} a & b \\\\ c & d \\end{matrix}",
        "\\begin{pmatrix} 1 \\\\ 2 \\\\ \\end{pmatrix}",
        "\\begin{bmatrix} & \\\\ & 1 \\end{bmatrix}",
        "\\begin{Bmatrix} 1 \\end{Bmatrix}\\begin{vmatrix} 1 \\end{vmatrix}\\begin{Vmatrix} 1 \\end{Vmatrix}",
    ] {
        accept(source);
    }
    accept("|x| = \\begin{cases} x & x \\ge 0 \\\\ -x & x < 0 \\end{cases}");
    reject("\\mathbf{R^2}", 9, "ASCII");
    reject("\\begin{cases} a & b \\\\ c \\end{cases}", 0, "same number");
}

#[test]
fn what_the_subset_refuses() {
    reject("", 0, "empty");
    reject("  ", 0, "empty");
    for name in [
        "def",
        "newcommand",
        "input",
        "include",
        "href",
        "url",
        "write",
        "csname",
        "|",
        "~",
        "begin{array}",
        "not",
        " ",
    ] {
        let at = parse(&format!("x \\{name}"), true).expect_err(name);
        assert_eq!(at.at, 2, "{name}: {}", at.message);
    }
    reject("x % y", 2, "Comments");
    reject("a~b", 1, "`~`");
    reject("#1", 0, "`#`");
    reject("$x$", 0, "`$`");
    reject("x \"y\"", 2, "`\"`");
    reject("a é", 2, "ASCII");
    reject("{x", 2, "`}` is missing");
    reject("x}", 1, "no `{`");
    reject("a & b", 2, "`&`");
    reject("a \\\\ b", 2, "rows");
    reject("\\right)", 0, "no `\\left`");
    reject("\\end{matrix}", 0, "no `\\begin`");
    reject("\\left( x", 8, "`\\right` is missing");
    reject("\\left< x \\right>", 5, "Use one of");
    reject("^2", 0, "needs something before");
    reject("\\, _2", 3, "needs something before");
    reject("x^2^3", 3, "second");
    reject("x_2_3", 3, "second");
    reject("x^2'", 3, "second");
    reject("x'''''", 5, "second");
    reject("x^", 2, "missing");
    reject("x^\\frac12", 2, "braces");
    reject("\\frac{}{2}", 5, "empty");
    reject("\\frac{1}", 8, "missing");
    reject("\\sqrt[]{2}", 6, "empty");
    reject("\\sqrt{}", 5, "empty");
    reject("\\mathcal{A1}", 10, "ASCII letters");
    reject("\\mathbf{\\alpha}", 8, "ASCII letters and digits");
    reject("\\text{a $ b}", 8, "`$`");
    reject("\\text{\\alpha}", 6, "command");
    reject("\\text{}", 6, "empty");
    reject("\\text{a", 7, "missing");
    reject("\\operatorname{a b}", 14, "letters");
    reject("\\begin{matrix} a", 16, "`\\end` is missing");
    reject("\\begin{matrix} a \\end{pmatrix}", 17, "ends with");
    reject("\\begin{matrix} \\end{matrix}", 0, "needs a cell");
    reject(
        "\\begin{matrix} a & b \\\\ c \\end{matrix}",
        0,
        "same number",
    );
    reject("\\begin{cases} a & b & c \\end{cases}", 20, "at most 2");
    reject("x = \\begin{aligned} a \\end{aligned}", 4, "whole formula");
    reject(
        "\\begin{matrix} \\begin{aligned} a \\end{aligned} \\end{matrix}",
        15,
        "whole",
    );
    let aligned = "\\begin{aligned} a &= b \\\\ c &= d \\end{aligned}";
    assert!(matches!(accept(aligned)[0], Node::Env(Env::Aligned, _)));
    assert!(parse(aligned, false).is_err(), "not inline");
}

#[test]
fn limits_at_and_over() {
    accept(&"x".repeat(MAX_CHARS));
    reject(&"x".repeat(MAX_CHARS + 1), MAX_CHARS, "4096");
    let nested = |n: usize| "{".repeat(n) + "x" + &"}".repeat(n);
    accept(&nested(MAX_DEPTH));
    reject(&nested(MAX_DEPTH + 1), MAX_DEPTH, "nested");
    let matrix = |rows: usize, columns: usize| {
        let row = vec!["1"; columns].join("&");
        format!(
            "\\begin{{matrix}}{}\\end{{matrix}}",
            vec![row; rows].join("\\\\")
        )
    };
    accept(&matrix(MAX_SIDE, MAX_SIDE));
    accept(&matrix(MAX_SIDE, 1).replace("\\end", "\\\\\\end"));
    assert!(parse(&matrix(MAX_SIDE + 1, 1), true).is_err());
    assert!(parse(&matrix(1, MAX_SIDE + 1), true).is_err());
}

fn piece() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<char>().prop_map(String::from),
        prop::sample::select(vec![
            "{",
            "}",
            "[",
            "]",
            "^",
            "_",
            "'",
            "&",
            "\\\\",
            "\\frac",
            "\\sqrt",
            "\\left",
            "\\right",
            "(",
            ".",
            "\\begin{matrix}",
            "\\end{matrix}",
            "\\begin{aligned}",
            "\\text{",
            "\\mathbf",
            "\\hat",
            "x",
            "1",
            " ",
        ])
        .prop_map(String::from),
    ]
}

proptest! {
    #[test]
    fn no_input_makes_the_parser_panic(parts in prop::collection::vec(piece(), 0..300)) {
        let source = parts.concat();
        for display in [false, true] {
            if let Err(error) = parse(&source, display) {
                prop_assert!(error.at <= source.chars().count());
            }
        }
    }
}

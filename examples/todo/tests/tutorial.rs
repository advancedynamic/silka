//! Keeps `docs/TUTORIAL.md` honest: every `rust` block in it is code from this
//! package. Blocks that only illustrate something are fenced `rust,ignore`.

const TUTORIAL: &str = include_str!("../../../docs/TUTORIAL.md");
const SOURCES: [&str; 2] = [
    include_str!("../src/main.rs"),
    include_str!("../src/bin/first_window.rs"),
];

/// Code with its comments and whitespace gone. The tutorial comments in its
/// readers' language and indents to suit the page; neither is a difference.
fn squeeze(code: &str) -> String {
    code.lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .flat_map(str::chars)
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// The contents of every block fenced exactly as `rust`.
fn blocks() -> Vec<String> {
    let mut found = Vec::new();
    let mut lines = TUTORIAL.lines();
    while let Some(line) = lines.next() {
        if line == "```rust" {
            let code: Vec<&str> = lines.by_ref().take_while(|l| *l != "```").collect();
            found.push(code.join("\n"));
        } else if line.starts_with("```") && line != "```" {
            for _ in lines.by_ref().take_while(|l| *l != "```") {}
        }
    }
    found
}

#[test]
fn every_rust_block_is_code_from_this_package() {
    let sources = SOURCES.map(squeeze);
    let blocks = blocks();
    assert!(blocks.len() >= 10, "only {} blocks found", blocks.len());

    for block in &blocks {
        // A comment holding `…` stands for lines left out.
        let mut pieces = vec![String::new()];
        for line in block.lines() {
            if line.trim_start().starts_with("//") && line.contains('…') {
                pieces.push(String::new());
            } else {
                let piece = pieces.last_mut().expect("never empty");
                piece.push_str(line);
                piece.push('\n');
            }
        }
        for piece in pieces {
            let code = squeeze(&piece);
            // What closes a shortened block matches anywhere, or nowhere.
            if code.chars().all(|c| "{}();".contains(c)) {
                continue;
            }
            assert!(
                sources.iter().any(|s| s.contains(&code)),
                "not in examples/todo any more:\n{piece}"
            );
        }
    }
}

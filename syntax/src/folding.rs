//! Line-based folding ranges for Cangjie sources: brace blocks and block comments.

use openidea_plugin::language_features::FoldRange;

pub fn compute(text: &str) -> Vec<FoldRange> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut stack: Vec<u32> = Vec::new();
    let mut line: u32 = 0;
    let mut i = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                let start = line;
                i += 2;
                let mut depth = 1u32;
                while i < bytes.len() && depth > 0 {
                    if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        if bytes[i] == b'\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                }
                if depth == 0 && line > start {
                    out.push(FoldRange { start_line: start, end_line: line, kind: "comment".into() });
                }
            }
            b'"' => {
                let triple = i + 2 < bytes.len() && bytes[i + 1] == b'"' && bytes[i + 2] == b'"';
                if triple {
                    i += 3;
                    while i < bytes.len() {
                        if i + 2 < bytes.len()
                            && bytes[i] == b'"'
                            && bytes[i + 1] == b'"'
                            && bytes[i + 2] == b'"'
                        {
                            i += 3;
                            break;
                        }
                        if bytes[i] == b'\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                } else {
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == b'\\' && i + 1 < bytes.len() {
                            i += 2;
                        } else if bytes[i] == b'"' {
                            i += 1;
                            break;
                        } else if bytes[i] == b'\n' {
                            line += 1;
                            i += 1;
                            break;
                        } else {
                            i += 1;
                        }
                    }
                }
            }
            b'\'' => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                    } else if bytes[i] == b'\'' {
                        i += 1;
                        break;
                    } else if bytes[i] == b'\n' {
                        line += 1;
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b'{' => {
                stack.push(line);
                i += 1;
            }
            b'}' => {
                if let Some(start) = stack.pop() {
                    if line > start {
                        out.push(FoldRange { start_line: start, end_line: line, kind: "region".into() });
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }

    out.sort_by_key(|r| (r.start_line, r.end_line));
    out.dedup_by(|a, b| a.start_line == b.start_line && a.end_line == b.end_line);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_multiline_blocks_and_comments() {
        let source = r#"class Foo {
    func bar(): Int64 {
        // { not a block
        let s = "}"
        if (true) {
            return 1
        }
        return 0
    }
}

/* multi
   line
   comment */
"#;
        let folds = compute(source);
        assert!(folds.contains(&FoldRange { start_line: 0, end_line: 9, kind: "region".into() }), "{folds:?}");
        assert!(folds.contains(&FoldRange { start_line: 1, end_line: 8, kind: "region".into() }), "{folds:?}");
        assert!(folds.contains(&FoldRange { start_line: 4, end_line: 6, kind: "region".into() }), "{folds:?}");
        assert!(folds.contains(&FoldRange { start_line: 11, end_line: 13, kind: "comment".into() }), "{folds:?}");
    }

    #[test]
    fn skips_single_line_blocks_and_strings() {
        let source = "main() { println(\"{\") }\nlet x = 1\n";
        assert!(compute(source).is_empty());
    }
}

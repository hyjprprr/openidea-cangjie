//! Cangjie syntax decorations: the base Scala stream mode stops `number` tokens at
//! digit separators (`1_234_567i64` → `1` + `_234_567i64`). This provider extends
//! those `number` nodes over the contiguous `variableName` / `number` tail using the
//! theme's `--syn-number` colours, so thousands separators and numeric type suffixes
//! get one continuous colour without rebuilding OpenIDEA.

mod installer;

use openidea_plugin::{
    Context, register_plugin,
    syntax_decorations::{SyntaxDecorationRequest, SyntaxDecorations, SyntaxMark, SyntaxNode},
    Error, Invocation, Plugin, Range,
};

/// Dark / light theme values matching `--syn-number` in OpenIDEA's Islands schemes.
const NUMBER_DARK: &str = "#2aacb8";
const NUMBER_LIGHT: &str = "#1750eb";

#[derive(Default)]
struct CangjieSyntax;

impl Plugin for CangjieSyntax {
    fn activate(&mut self, _: &Context) -> Result<(), Error> {
        installer::prompt_if_missing();
        Ok(())
    }

    fn run_command(&mut self, id: &str, _: &Invocation, _: Option<&str>) -> Result<Option<String>, Error> {
        if installer::is_install_command(id) {
            return installer::run_install_command(id);
        }
        Err(Error::NotFound(id.into()))
    }
}

/// Ranges where a `number` node is preceded by, or followed by, contiguous numeric
/// tail nodes (`_234_567`, `i64`, `u32`, `f64`, ...). Requires the flat, position-ordered
/// node snapshot the host provides.
pub fn extended_number_ranges(nodes: &[SyntaxNode]) -> Vec<Range> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        if nodes[i].name != "number" {
            i += 1;
            continue;
        }
        let start = nodes[i].range.start;
        let mut end = nodes[i].range.end;
        let mut j = i + 1;
        while j < nodes.len()
            && nodes[j].range.start.line == end.line
            && nodes[j].range.start.character == end.character
            && (nodes[j].name == "variableName" || nodes[j].name == "number")
        {
            end = nodes[j].range.end;
            j += 1;
        }
        if end != nodes[i].range.end {
            out.push(Range::new(start, end));
        }
        i = j.max(i + 1);
    }
    out
}

impl SyntaxDecorations for CangjieSyntax {
    fn syntax_decorations(&mut self, request: &SyntaxDecorationRequest) -> Vec<SyntaxMark> {
        if request.document.language != "cangjie" {
            return Vec::new();
        }
        extended_number_ranges(&request.nodes)
            .into_iter()
            .map(|range| SyntaxMark::colored(range, NUMBER_DARK, NUMBER_LIGHT))
            .collect()
    }
}

register_plugin!(CangjieSyntax, syntax_decorations);

#[cfg(test)]
mod tests {
    use super::extended_number_ranges;
    use openidea_plugin::{syntax_decorations::SyntaxNode, Position, Range};

    fn node(name: &str, line: u32, from: u32, to: u32) -> SyntaxNode {
        SyntaxNode {
            name: name.into(),
            range: Range::new(Position::new(line, from), Position::new(line, to)),
            parent: None,
        }
    }

    #[test]
    fn extends_underscored_literals_and_suffixes() {
        // let dec = 1_234_567i64
        let nodes = vec![
            node("variableName", 1, 4, 7),
            node("number", 1, 12, 13),
            node("variableName", 1, 13, 23),
        ];
        assert_eq!(extended_number_ranges(&nodes), vec![Range::new(Position::new(1, 12), Position::new(1, 23))]);
    }

    #[test]
    fn leaves_plain_numbers_and_separated_identifiers_alone() {
        let nodes = vec![
            node("number", 1, 12, 15),
            node("operator", 1, 16, 17),
            node("variableName", 1, 18, 21),
        ];
        assert!(extended_number_ranges(&nodes).is_empty());
    }
}

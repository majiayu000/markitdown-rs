use markitdown_core::{Options, StreamInfo, convert_document, convert_with};
use serde_json::{Value, json};

fn notebook(cells: Value, metadata: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "nbformat": 4,
        "nbformat_minor": 4,
        "cells": cells,
        "metadata": metadata,
    }))
    .unwrap()
}

#[test]
fn mixed_notebook_cells_retain_separators_fences_and_first_array_heading() {
    let bytes = notebook(
        json!([
            {"cell_type": "markdown", "metadata": {}, "source": []},
            {"cell_type": "markdown", "metadata": {}, "source": "# Heading string"},
            {"cell_type": "markdown", "metadata": {}, "source": ["Intro\n", "#  标题 ✨ \n", "Notes"]},
            {"cell_type": "code", "metadata": {}, "source": ["x = 1\n", "print(x)\n"], "outputs": [], "execution_count": null},
            {"cell_type": "raw", "metadata": {}, "source": "verbatim"},
            {"cell_type": "markdown", "metadata": {}, "source": ["# Later"]},
            {"cell_type": "markdown", "metadata": {}, "source": ""},
        ]),
        json!({}),
    );
    let info = StreamInfo::from_path("report.ipynb");
    let opts = Options::default();
    let raw = convert_with("IpynbConverter", &bytes, &info, &opts).unwrap();
    assert_eq!(raw.title.as_deref(), Some("标题 ✨"));
    assert_eq!(
        raw.markdown,
        "\n\n# Heading string\n\nIntro\n#  标题 ✨ \nNotes\n\n```python\nx = 1\nprint(x)\n\n```\n\n```\nverbatim\n```\n\n# Later\n\n"
    );
    let doc = convert_document(&bytes, &info, &opts).unwrap();
    assert_eq!(doc.title, raw.title);
    assert_eq!(doc.markdown, raw.markdown.replace("✨ \n", "✨\n"));
}

#[test]
fn metadata_wins_and_many_lines_concatenate_without_extra_breaks() {
    let line = "data = 'hello'\n";
    let cells = json!([
        {"cell_type": "markdown", "metadata": {}, "source": ["# Derived\n"]},
        {"cell_type": "code", "metadata": {}, "source": vec![line; 512], "outputs": [], "execution_count": null},
    ]);
    let expected = format!("# Derived\n\n```python\n{}\n```", line.repeat(512));
    for title in ["Named", ""] {
        let bytes = notebook(cells.clone(), json!({"title": title}));
        let doc = convert_document(
            &bytes,
            &StreamInfo::from_path("report.ipynb"),
            &Options::default(),
        )
        .unwrap();
        assert_eq!(doc.title.as_deref(), Some(title));
        assert_eq!(doc.markdown, expected);
    }
}

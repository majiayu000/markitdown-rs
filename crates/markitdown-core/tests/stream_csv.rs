//! Sniff logical records before handing an unhinted stream to CsvConverter.
use markitdown_core::{StreamInfo, convert};

fn markdown(text: &str) -> String {
    convert(text.as_bytes(), &StreamInfo::default(), &Default::default()).unwrap()
}

#[test]
fn quoted_commas_are_not_column_breaks() {
    let csv = "city,region\n\"London, UK\",England\nDublin,Ireland\n";
    assert_eq!(
        markdown(csv),
        "| city | region |\n| --- | --- |\n| London, UK | England |\n| Dublin | Ireland |"
    );
}

#[test]
fn doubled_quotes_and_line_breaks_stay_inside_the_field() {
    let csv = "item,note\r\nA,\"red, \"\"blue\"\"\r\nand green\"\r\nB,yellow\r\n";
    assert_eq!(
        markdown(csv),
        "| item | note |\n| --- | --- |\n| A | red, \"blue\" and green |\n| B | yellow |"
    );
}

#[test]
fn ordinary_commas_in_notes_do_not_imply_a_table() {
    let notes =
        "Here are the names, in order.\nWe chose \"Lake, Hill\" as the label, then stopped.\n";
    assert_eq!(markdown(notes), notes);
}

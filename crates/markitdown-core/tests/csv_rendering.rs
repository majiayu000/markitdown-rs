use markitdown_core::{Options, StreamInfo, convert};

fn csv(input: &str) -> String {
    convert(
        input.as_bytes(),
        &StreamInfo::from_path("report.csv"),
        &Options::default(),
    )
    .unwrap()
}

#[test]
fn pads_ragged_rows_and_keeps_interior_blank_records() {
    assert_eq!(
        csv("\nRegion,Price\r\n\r\n西区,1,note\n\nNorth\n\n"),
        "| Region | Price |  |\n| --- | --- | --- |\n| 西区 | 1 | note |\n|  |  |  |\n| North |  |  |"
    );
}

#[test]
fn escapes_only_backslashes_before_pipes_and_collapses_crlf_once() {
    for count in 0..=5 {
        let slashes = "\\".repeat(count);
        let escaped = "\\".repeat(2 * count + 1);
        assert_eq!(
            csv(&format!(
                "a,b\n\"{slashes}|北\r\nx\ry\nz\",{slashes}x|{slashes}\n"
            )),
            format!("| a | b |\n| --- | --- |\n| {escaped}|北 x y z | {slashes}x\\|{slashes} |")
        );
    }
}

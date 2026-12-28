use super::*;
use Row::{Full, Pair};

const UNIFIED: bool = false;
const SPLIT: bool = true;

fn batch(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

fn assert_mapping(patch: &Patch) {
    assert_eq!(patch.row_count(UNIFIED), patch.lines.len());

    for source in 0..patch.lines.len() {
        assert_eq!(patch.row(UNIFIED, source), Full(source));
        assert_eq!(patch.row_for_line(UNIFIED, source), source);

        let row = patch.row_for_line(SPLIT, source);
        match patch.row(SPLIT, row) {
            Full(i) => assert_eq!(i, source),
            Pair(left, right) => assert!(left == Some(source) || right == Some(source)),
        }
    }
}

#[test]
fn root_commit_starts_at_one_and_keeps_raw_signs() {
    let mut patch = Patch::default();
    patch.append(batch(&[
        "diff --git a/new b/new",
        "new file mode 100644",
        "index 0000000..f0ba451",
        "--- /dev/null",
        "+++ b/new",
        "@@ -0,0 +1,3 @@",
        "+first",
        "+",
        "+++ b/inside",
    ]));

    assert_eq!(patch.files, [0]);
    assert_eq!(patch.lines[0].kind, Kind::File);
    for line in &patch.lines[1..5] {
        assert_eq!((line.kind, line.old, line.new), (Kind::Meta, None, None));
    }
    assert_eq!(patch.lines[5].kind, Kind::Hunk);

    for (number, source) in (1..=3).zip(6..9) {
        let line = &patch.lines[source];
        assert_eq!(
            (line.kind, line.old, line.new),
            (Kind::Add, None, Some(number))
        );
        assert_eq!(patch.row(SPLIT, source), Pair(None, Some(source)));
    }

    assert_eq!(patch.lines[8].text, "+++ b/inside");
    assert_mapping(&patch);
}

#[test]
fn hunk_ranges_distinguish_headers_from_content_and_restart_numbers() {
    let mut patch = Patch::default();
    patch.append(batch(&[
        "diff --git a/app b/app",
        "--- a/app",
        "+++ b/app",
        "@@ -7,4 +10,5 @@ fn f()",
        " context",
        "--- a/inside",
        "-",
        "+++ b/inside",
        "+line",
        "+",
        " ",
        "@@ -100 +200 @@",
        "-foo",
        "+bar",
        "@@ -150,2 +245,0 @@",
        "-a",
        "-b",
    ]));

    let fields = |i: usize| {
        let line = &patch.lines[i];
        (line.kind, line.old, line.new)
    };
    assert_eq!(fields(4), (Kind::Context, Some(7), Some(10)));
    assert_eq!(fields(5), (Kind::Remove, Some(8), None));
    assert_eq!(fields(7), (Kind::Add, None, Some(11)));
    assert_eq!(fields(10), (Kind::Context, Some(10), Some(14)));

    assert_eq!(fields(12), (Kind::Remove, Some(100), None));
    assert_eq!(fields(13), (Kind::Add, None, Some(200)));
    assert_eq!(fields(16), (Kind::Remove, Some(151), None));

    assert_eq!(patch.row(SPLIT, 4), Pair(Some(4), Some(4)));
    assert_eq!(patch.row(SPLIT, 5), Pair(Some(5), Some(7)));
    assert_eq!(patch.row(SPLIT, 6), Pair(Some(6), Some(8)));
    assert_eq!(patch.row(SPLIT, 7), Pair(None, Some(9)));

    assert_eq!(patch.row(SPLIT, 9), Full(11));
    assert_eq!(patch.row(SPLIT, 13), Pair(Some(16), None));
    assert_mapping(&patch);
}

#[test]
fn blank_context_splits_changes_and_exhausted_ranges_do_not_number_metadata() {
    let mut patch = Patch::default();
    patch.append(batch(&[
        "@@ -42,2 +90,2 @@",
        "-old",
        "",
        "+new",
        "--- a/next",
        "+++ b/next",
    ]));

    assert_eq!(patch.row(SPLIT, 1), Pair(Some(1), None));
    assert_eq!(patch.row(SPLIT, 2), Pair(Some(2), Some(2)));
    assert_eq!(patch.lines[2].old, Some(43));
    assert_eq!(patch.lines[2].new, Some(90));
    assert_eq!(patch.row(SPLIT, 3), Pair(None, Some(3)));
    assert_eq!(patch.lines[3].new, Some(91));

    assert_eq!(patch.lines[4].kind, Kind::Meta);
    assert_eq!(patch.lines[5].kind, Kind::Meta);
    assert_mapping(&patch);
}

#[test]
fn rename_binary_and_empty_files_have_navigable_headers_without_hunks() {
    let mut patch = Patch::default();
    assert_eq!(patch.file_at(0), None);

    patch.append(batch(&[
        "diff --git a/old name b/new name",
        "similarity index 100%",
        "rename from old name",
        "rename to new name",
        "diff --git a/image b/image",
        "index 21050a1..1f654aa 100644",
        "Binary files a/image and b/image differ",
        "diff --git a/empty b/empty",
        "new file mode 100644",
        "index 0000000..e69de29",
    ]));

    assert_eq!(patch.files, [0, 4, 7]);
    for (i, file) in [0, 0, 0, 0, 1, 1, 1, 2, 2, 2].into_iter().enumerate() {
        assert_eq!(patch.file_at(i), Some(file));
        assert_eq!(patch.row(SPLIT, i), Full(i));
        assert_eq!((patch.lines[i].old, patch.lines[i].new), (None, None));
    }
    assert_eq!(patch.file_at(10), None);
}

#[test]
fn split_alignment_is_independent_of_batch_boundaries() {
    let input = [
        "diff --git a/a b/a",
        "@@ -1,5 +1,4 @@",
        "-1",
        "-2",
        "-3",
        "+a",
        "+b",
        " context",
        "-5",
        "+d",
        "@@ -8 +7,0 @@",
        "-end",
        "diff --git a/b b/b",
        "@@ -0,0 +1 @@",
        "+first",
    ];

    let mut whole = Patch::default();
    whole.append(batch(&input));
    assert_eq!(whole.row(SPLIT, 4), Pair(Some(4), None));
    assert_eq!(whole.row(SPLIT, 6), Pair(Some(8), Some(9)));
    assert_eq!(whole.row(SPLIT, 8), Pair(Some(11), None));
    assert_eq!(whole.row(SPLIT, 9), Full(12));
    assert_eq!(whole.row(SPLIT, 11), Pair(None, Some(14)));

    for cut in 0..=input.len() {
        let mut patch = Patch::default();
        patch.append(batch(&input[..cut]));
        assert_mapping(&patch);

        patch.append(Vec::new());
        patch.append(batch(&input[cut..]));

        assert_eq!(patch.lines, whole.lines);
        assert_eq!(patch.files, whole.files);
        assert_eq!(patch.split, whole.split);
        assert_eq!(patch.split_by_source, whole.split_by_source);
    }
}

#[test]
fn missing_newline_markers_do_not_consume_line_numbers_or_break_pairs() {
    let mut patch = Patch::default();
    patch.append(batch(&[
        "@@ -9 +6 @@",
        "-old",
        "\\ No newline at end of file",
    ]));
    assert_eq!(patch.row(SPLIT, 1), Pair(Some(1), None));

    patch.append(batch(&["+new", "\\ No newline at end of file"]));
    assert_eq!(patch.row(SPLIT, 1), Pair(Some(1), Some(3)));
    assert_eq!(patch.row(SPLIT, 2), Full(2));
    assert_eq!(patch.row(SPLIT, 3), Full(4));
    assert_eq!(patch.lines[3].new, Some(6));
    assert_mapping(&patch);
}

#[test]
fn large_replacement_fills_existing_rows_in_place_one_line_at_a_time() {
    const LINES: usize = 20_000;

    let mut patch = Patch::default();
    patch.append(vec![format!("@@ -1,{LINES} +1,{LINES} @@")]);
    for _ in 0..LINES {
        patch.append(vec!["-old".into()]);
    }
    assert_eq!(patch.row_count(SPLIT), LINES + 1);

    for i in 1..=LINES {
        patch.append(vec!["+new".into()]);
        assert_eq!(patch.row_count(SPLIT), LINES + 1);
        assert_eq!(patch.row(SPLIT, i), Pair(Some(i), Some(LINES + i)));
        assert_eq!(patch.lines[LINES + i].new, Some(i));
    }
    assert_mapping(&patch);
}

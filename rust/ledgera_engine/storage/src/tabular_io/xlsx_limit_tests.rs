use super::*;
use std::io::Write;

fn sheet(name: &str, cells: &[(u32, u16, &str)]) -> String {
    let path = std::env::temp_dir().join(format!("ledgera-{name}-{}.xlsx", std::process::id()));
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    for (row, column, value) in cells {
        sheet.write_string(*row, *column, *value).unwrap();
    }
    workbook.save(&path).unwrap();
    path.to_string_lossy().into_owned()
}

fn read(path: &str) -> StorageResult<Option<SheetRows>> {
    let result = read_xlsx_rows(path, 10_000_000, 1_000, "XLSX import");
    let _ = fs::remove_file(path);
    result
}

#[test]
fn rows_keep_their_columns_and_numbers() {
    let path = sheet("xlsx-plain", &[(0, 0, "Date"), (0, 1, "Note"), (1, 1, "a"), (3, 0, "b")]);
    let rows = read(&path).unwrap().unwrap();
    assert_eq!(rows.iter().map(|row| row.0).collect::<Vec<_>>(), [2, 3, 4]);
    assert_eq!(rows[0].1["note"], "a");
    assert_eq!(rows[2].1["date"], "b");
}

#[test]
fn far_corners_are_refused_before_the_table_is_built() {
    let wide = sheet("xlsx-wide", &[(0, 0, "date"), (600, 16_383, "x")]);
    assert!(read(&wide).unwrap_err().contains("cell limit"));
    let tall = sheet("xlsx-tall", &[(0, 0, "date"), (1_048_575, 0, "x")]);
    assert!(read(&tall).unwrap_err().contains("row limit (1000)"));
}

#[test]
fn a_file_that_unpacks_too_large_is_refused() {
    let path = std::env::temp_dir().join(format!("ledgera-xlsx-bomb-{}.xlsx", std::process::id()));
    let mut archive = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for name in ["a.xml", "b.xml"] {
        archive.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(&[b' '; 60_000]).unwrap();
    }
    archive.finish().unwrap();
    let path = path.to_string_lossy().into_owned();
    assert!(check_xlsx_unpacked_size(&path, 120_000, "XLSX import").is_ok());
    let error = check_xlsx_unpacked_size(&path, 119_999, "XLSX import").unwrap_err();
    assert!(error.contains("too large when unpacked"), "{error}");
    let _ = fs::remove_file(path);
}

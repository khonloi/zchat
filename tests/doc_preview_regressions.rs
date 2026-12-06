//! Integration regressions migrated from inline `src/doc_preview.rs` unit tests.

use std::io::{self, Cursor, Write};
use zalo_rust::doc_preview::{extract_text, extract_text_with_zip_budget, ZipPreviewBudget};

const TOO_LARGE: &str = "File quá lớn để xem trước";
const WORD_XML: &[u8] = b"<document><p><t>Hello</t></p></document>";
const SLIDE_XML: &[u8] = b"<slide><p><t>Hello</t></p></slide>";

fn zip_fixture(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, contents) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(contents).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn preview_with_limits(
    bytes: &[u8],
    ext: &str,
    entry_limit: u64,
    total_limit: u64,
) -> Result<String, String> {
    extract_text_with_zip_budget(
        bytes,
        ext,
        ZipPreviewBudget {
            entry_limit,
            remaining: total_limit,
        },
    )
}

#[test]
fn docx_preview_accepts_entry_at_limit() {
    let file = zip_fixture(&[("word/document.xml", WORD_XML)]);
    let size = WORD_XML.len() as u64;
    assert_eq!(
        preview_with_limits(&file, "docx", size, size).unwrap(),
        "Hello"
    );
}

#[test]
fn docx_preview_rejects_entry_one_byte_over_limit() {
    let file = zip_fixture(&[("word/document.xml", WORD_XML)]);
    let size = WORD_XML.len() as u64;
    assert_eq!(
        preview_with_limits(&file, "docx", size - 1, size).unwrap_err(),
        TOO_LARGE
    );
}

#[test]
fn pptx_preview_rejects_slides_over_total_limit() {
    let file = zip_fixture(&[
        ("ppt/slides/slide1.xml", SLIDE_XML),
        ("ppt/slides/slide2.xml", SLIDE_XML),
    ]);
    let size = SLIDE_XML.len() as u64;
    assert_eq!(
        preview_with_limits(&file, "pptx", size, 2 * size).unwrap(),
        "--- Slide 1 ---\nHello\n\n--- Slide 2 ---\nHello"
    );
    assert_eq!(
        preview_with_limits(&file, "pptx", size, 2 * size - 1).unwrap_err(),
        TOO_LARGE
    );
}

#[test]
fn spreadsheet_preview_rejects_zip_over_total_limit_for_all_spreadsheet_extensions() {
    let file = zip_fixture(&[("one.xml", b"hello"), ("two.xml", b"world")]);
    for ext in ["xlsx", "xlsm", "xlsb", "ods", "XLS"] {
        assert_eq!(
            preview_with_limits(&file, ext, 5, 9).unwrap_err(),
            TOO_LARGE,
            "{ext}"
        );
    }
}

#[test]
fn spreadsheet_preview_rejects_corrupt_entry_during_preflight() {
    let mut file = zip_fixture(&[("unused.xml", b"preview payload")]);
    let start = file
        .windows(b"preview payload".len())
        .position(|window| window == b"preview payload")
        .unwrap();
    file[start] ^= 1;

    let error = preview_with_limits(&file, "xlsx", 128, 256).unwrap_err();
    assert!(error.starts_with("Không đọc được unused.xml"), "{error}");
}

#[test]
fn xlsx_preview_reads_named_sheet_through_calamine() {
    let file = zip_fixture(&[
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Example" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        (
            "xl/worksheets/sheet1.xml",
            br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Hello</t></is></c></row></sheetData></worksheet>"#,
        ),
    ]);

    assert_eq!(
        extract_text(&file, "xlsx").unwrap(),
        "=== [Sheet: Example] ===\nHello"
    );
}

#[test]
fn docx_preview_stops_reading_at_one_byte_over_limit() {
    let mut budget = ZipPreviewBudget {
        entry_limit: 3,
        remaining: 8,
    };
    let mut input = Cursor::new(b"abcde");
    assert_eq!(
        budget
            .copy_entry(&mut input, 2, "example", &mut io::sink())
            .unwrap_err(),
        TOO_LARGE
    );
    assert_eq!(input.position(), 4);
}

#[test]
fn docx_preview_charges_larger_declared_size_to_total() {
    let mut budget = ZipPreviewBudget {
        entry_limit: 4,
        remaining: 4,
    };
    budget
        .copy_entry(&b"a"[..], 3, "first", &mut io::sink())
        .unwrap();

    let mut input = Cursor::new(b"bc");
    assert_eq!(
        budget
            .copy_entry(&mut input, 2, "second", &mut io::sink())
            .unwrap_err(),
        TOO_LARGE
    );
    assert_eq!(input.position(), 0);
}

#[test]
fn xlsx_preview_keeps_raw_xml_fallback() {
    let file = zip_fixture(&[(
        "xl/worksheets/sheet1.xml",
        br#"<worksheet><sheetData><row><c r="A1"><v>42</v></c></row></sheetData></worksheet>"#,
    )]);

    assert_eq!(
        extract_text(&file, "xlsx").unwrap(),
        "=== [Sheet: Sheet1] ===\n42"
    );
}

#[test]
fn xls_preview_reads_ole_workbook() {
    fn record(workbook: &mut Vec<u8>, id: u16, data: &[u8]) {
        workbook.extend_from_slice(&id.to_le_bytes());
        workbook.extend_from_slice(&(data.len() as u16).to_le_bytes());
        workbook.extend_from_slice(data);
    }

    let mut workbook = Vec::new();
    let mut sheet = Vec::new();
    record(&mut sheet, 0x0809, &[0, 6, 0x10, 0]);
    let mut number = vec![0; 6];
    number.extend_from_slice(&42.0_f64.to_le_bytes());
    record(&mut sheet, 0x0203, &number);
    record(&mut sheet, 0x000A, &[]);

    record(&mut workbook, 0x0809, &[0, 6, 5, 0]);
    let mut bound_sheet = 31_u32.to_le_bytes().to_vec();
    bound_sheet.extend_from_slice(b"\0\0\x07\0Example");
    record(&mut workbook, 0x0085, &bound_sheet);
    record(&mut workbook, 0x000A, &[]);
    assert_eq!(workbook.len(), 31);
    workbook.extend_from_slice(&sheet);

    let mut compound = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    compound
        .create_stream("/Workbook")
        .unwrap()
        .write_all(&workbook)
        .unwrap();
    let bytes = compound.into_inner().into_inner();

    assert_eq!(
        extract_text(&bytes, "xls").unwrap(),
        "=== [Sheet: Example] ===\n42"
    );
}

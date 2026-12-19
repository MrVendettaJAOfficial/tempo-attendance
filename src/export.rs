//! Export helpers: CSV, XLSX (minimal zip with inline strings) and PDF (simple text pages).
//! Everything is written by hand so no extra crates are needed.

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

fn csv_cell(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub fn csv_bytes(headers: &[String], rows: &[Vec<String>]) -> Vec<u8> {
    let mut lines = Vec::with_capacity(rows.len() + 1);
    let header_line = headers.iter().map(|h| csv_cell(h)).collect::<Vec<_>>().join(",");
    lines.push(header_line);
    for row in rows {
        lines.push(row.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
    }
    let mut out = Vec::new();
    out.extend_from_slice(&[0xEF, 0xBB, 0xBF]); // BOM so Excel reads UTF-8
    out.extend_from_slice(lines.join("\r\n").as_bytes());
    out
}

// ---------------------------------------------------------------------------
// XLSX
// ---------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn column_name(mut index: usize) -> String {
    let mut name = String::new();
    index += 1;
    while index > 0 {
        let rem = (index - 1) % 26;
        name.insert(0, (b'A' + rem as u8) as char);
        index = (index - 1) / 26;
    }
    name
}

fn zip_store(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offset: u32 = 0;
    for (name, data) in files {
        let crc = crc32(data);
        let size = data.len() as u32;
        let name_bytes = name.as_bytes();
        // Local file header
        out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0u16.to_le_bytes()); // date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
        // Central directory record
        central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attr
        central.extend_from_slice(&0u32.to_le_bytes()); // external attr
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
        offset = out.len() as u32;
    }
    let central_start = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    // End of central directory
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn build_sheet(headers: &[String], rows: &[Vec<String>]) -> String {
    let mut sheet = String::new();
    sheet.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>");
    sheet.push_str("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>");
    let all = std::iter::once(headers).chain(rows.iter().map(|r| r.as_slice()));
    for (row_index, row) in all.enumerate() {
        let row_num = row_index + 1;
        let style = if row_index == 0 { " s=\"1\"" } else { "" };
        sheet.push_str(&format!("<row r=\"{row_num}\">"));
        for (col_index, cell) in row.iter().enumerate() {
            let reference = format!("{}{}", column_name(col_index), row_num);
            let cleaned = cell.trim();
            if row_index > 0 && is_number(cleaned) {
                sheet.push_str(&format!("<c r=\"{reference}\"{style}><v>{cleaned}</v></c>"));
            } else {
                sheet.push_str(&format!(
                    "<c r=\"{reference}\" t=\"inlineStr\"{style}><is><t xml:space=\"preserve\">{}</t></is></c>",
                    xml_escape(cell)
                ));
            }
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    sheet
}

fn is_number(value: &str) -> bool {
    if value.is_empty() || value.len() > 20 {
        return false;
    }
    value.parse::<f64>().is_ok() && !value.starts_with('0') || value == "0"
}

pub fn xlsx_bytes(sheet_name: &str, headers: &[String], rows: &[Vec<String>]) -> Vec<u8> {
    let safe_name: String = sheet_name
        .chars()
        .filter(|c| !matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']'))
        .take(28)
        .collect();
    let safe_name = if safe_name.trim().is_empty() {
        "Sheet1".to_string()
    } else {
        safe_name
    };
    let files: Vec<(&str, Vec<u8>)> = vec![
        (
            "[Content_Types].xml",
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#.to_vec(),
        ),
        (
            "_rels/.rels",
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_vec(),
        ),
        (
            "xl/workbook.xml",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
                xml_escape(&safe_name)
            )
            .into_bytes(),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.to_vec(),
        ),
        (
            "xl/styles.xml",
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs></styleSheet>"#.to_vec(),
        ),
        ("xl/worksheets/sheet1.xml", build_sheet(headers, rows).into_bytes()),
    ];
    zip_store(&files)
}

// ---------------------------------------------------------------------------
// PDF
// ---------------------------------------------------------------------------

fn pdf_escape(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 32 => out.push(' '),
            c if (c as u32) > 126 => out.push('?'),
            c => out.push(c),
        }
    }
    out
}

fn text_width(text: &str, font_size: f32) -> f32 {
    text.chars().count() as f32 * font_size * 0.52
}

fn fit_text(text: &str, max_width: f32, font_size: f32) -> String {
    if text_width(text, font_size) <= max_width {
        return text.to_string();
    }
    let max_chars = ((max_width / (font_size * 0.52)).floor() as usize).saturating_sub(1);
    let mut short: String = text.chars().take(max_chars).collect();
    short.push('~');
    short
}

pub fn pdf_bytes(title: &str, subtitle: &str, headers: &[String], rows: &[Vec<String>]) -> Vec<u8> {
    // Landscape A4: 842 x 595 points.
    let page_w = 842.0f32;
    let page_h = 595.0f32;
    let margin = 30.0f32;
    let usable = page_w - margin * 2.0;
    let col_count = headers.len().max(1);
    let col_w = usable / col_count as f32;
    let font_size = if col_count > 9 { 6.0 } else if col_count > 6 { 7.0 } else { 8.0 };
    let line_h = font_size + 4.0;
    let rows_per_page = ((page_h - margin * 2.0 - 70.0) / line_h).floor().max(1.0) as usize;

    let mut pages: Vec<String> = Vec::new();
    let chunks: Vec<&[Vec<String>]> = if rows.is_empty() {
        vec![&[][..]]
    } else {
        rows.chunks(rows_per_page).collect()
    };

    for (page_index, chunk) in chunks.iter().enumerate() {
        let mut content = String::new();
        content.push_str("BT\n");
        content.push_str(&format!("1 0 0 1 {margin} {:.2} Tm\n", page_h - margin - 14.0));
        content.push_str(&format!("/F2 14 Tf ({}) Tj\n", pdf_escape(title)));
        content.push_str(&format!("1 0 0 1 {margin} {:.2} Tm\n", page_h - margin - 30.0));
        content.push_str(&format!("/F1 9 Tf ({}) Tj\n", pdf_escape(subtitle)));
        content.push_str(&format!(
            "1 0 0 1 {margin} {:.2} Tm\n",
            page_h - margin - 26.0
        ));
        content.push_str(&format!("/F1 8 Tf (Page {}) Tj\n", page_index + 1));

        let mut y = page_h - margin - 58.0;
        content.push_str(&format!("1 0 0 1 {margin} {y:.2} Tm\n/F2 {font_size} Tf\n"));
        for (i, head) in headers.iter().enumerate() {
            let x = i as f32 * col_w;
            let cell = fit_text(head, col_w - 4.0, font_size);
            content.push_str(&format!("1 0 0 1 {:.2} {y:.2} Tm ({}) Tj\n", margin + x, pdf_escape(&cell)));
        }
        y -= line_h;
        content.push_str(&format!("1 0 0 1 {margin} {y:.2} Tm\n/F1 {font_size} Tf\n"));
        // Header underline
        content.push_str(&format!(
            "0.5 w 0.6 0.6 0.6 RG {} {:.2} m {} {:.2} l S\n",
            margin,
            y + line_h - 3.0,
            page_w - margin,
            y + line_h - 3.0
        ));
        for (row_i, row) in chunk.iter().enumerate() {
            y -= line_h;
            if row_i > 0 && row_i % 2 == 0 {
                // keep simple, no background
            }
            for (i, cell) in row.iter().enumerate() {
                if i >= col_count {
                    break;
                }
                let x = i as f32 * col_w;
                let text = fit_text(cell, col_w - 4.0, font_size);
                content.push_str(&format!(
                    "1 0 0 1 {:.2} {y:.2} Tm ({}) Tj\n",
                    margin + x,
                    pdf_escape(&text)
                ));
            }
        }
        content.push_str("ET\n");
        pages.push(content);
    }

    // Build PDF objects.
    let page_count = pages.len();
    let font_regular_id = 3 + page_count * 2;
    let font_bold_id = font_regular_id + 1;

    let mut objects: Vec<String> = Vec::new();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    let kids = (0..page_count)
        .map(|i| format!("{} 0 R", 3 + i * 2))
        .collect::<Vec<_>>()
        .join(" ");
    objects.push(format!("<< /Type /Pages /Kids [{kids}] /Count {page_count} >>"));

    for (i, content) in pages.iter().enumerate() {
        let page_id = 3 + i * 2;
        let content_id = page_id + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w} {page_h}] /Resources << /Font << /F1 {font_regular_id} 0 R /F2 {font_bold_id} 0 R >> >> /Contents {content_id} 0 R >>"
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            content
        ));
    }
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_string());

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets: Vec<usize> = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, object));
    }
    let xref_pos = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    pdf.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        pdf.push_str(&format!("{:010} 00000 n \n", offset));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        objects.len() + 1,
        xref_pos
    ));
    pdf.into_bytes()
}

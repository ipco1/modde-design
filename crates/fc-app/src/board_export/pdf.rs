//! A one-page PDF holding one JPEG picture (DR14.1.2). PDF readers decode JPEG themselves (`/DCTDecode`), so the
//! file is the JPEG bytes plus a few hundred bytes of PDF structure and needs no PDF library.

/// Page points per picture pixel: a 96 dpi screen picture printed at its size (72 points per inch).
const POINTS_PER_PIXEL: f32 = 0.75;

/// A PDF file of one page the size of the picture, showing `jpeg` (a baseline JPEG of `width` × `height` pixels).
pub fn one_page_with_jpeg(jpeg: &[u8], width: u32, height: u32) -> Vec<u8> {
    let page_width = width as f32 * POINTS_PER_PIXEL;
    let page_height = height as f32 * POINTS_PER_PIXEL;
    let content = format!("q {page_width:.2} 0 0 {page_height:.2} 0 0 cm /Im0 Do Q\n");
    let mut out: Vec<u8> = Vec::with_capacity(jpeg.len() + 1024);
    let mut offsets: Vec<usize> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut object = |out: &mut Vec<u8>, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    object(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    object(&mut out, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_width:.2} {page_height:.2}] \
         /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
    );
    object(&mut out, page.as_bytes());
    let mut image = format!(
        "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB \
         /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        jpeg.len()
    )
    .into_bytes();
    image.extend_from_slice(jpeg);
    image.extend_from_slice(b"\nendstream");
    object(&mut out, &image);
    let mut contents = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    contents.extend_from_slice(content.as_bytes());
    contents.extend_from_slice(b"endstream");
    object(&mut out, &contents);
    let xref_at = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    let trailer = format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n", offsets.len() + 1);
    out.extend_from_slice(trailer.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pdf_has_one_page_the_jpeg_and_a_cross_reference_table_that_points_at_its_objects() {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xD9];
        let pdf = one_page_with_jpeg(&jpeg, 400, 200);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/MediaBox [0 0 300.00 150.00]"));
        assert!(text.contains("/Count 1"));
        assert!(pdf.windows(jpeg.len()).any(|window| window == jpeg));
        let xref_at: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        // Everything from the table on is ASCII; the offsets count bytes of the file.
        let table = std::str::from_utf8(&pdf[xref_at..]).unwrap();
        assert!(table.starts_with("xref"));
        let first_offset: usize = table.lines().nth(3).unwrap()[..10].parse().unwrap();
        assert!(pdf[first_offset..].starts_with(b"1 0 obj"));
    }
}

//! A PDF with one picture on each page. Small enough to write here.

/// One page, already packed as a JPEG.
#[derive(Clone)]
pub struct Sheet {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub gray: bool,
    /// Dots per inch, which gives the size of the paper.
    pub dpi: u32,
}

/// Packs a scanned picture. Gray stays gray, so the file stays small.
pub fn sheet(png: &[u8], dpi: u32) -> Result<Sheet, image::ImageError> {
    let picture = image::load_from_memory_with_format(png, image::ImageFormat::Png)?;
    let gray = !picture.color().has_color();
    let picture = if gray {
        image::DynamicImage::ImageLuma8(picture.into_luma8())
    } else {
        image::DynamicImage::ImageRgb8(picture.into_rgb8())
    };
    let mut jpeg = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85);
    picture.write_with_encoder(encoder)?;
    Ok(Sheet {
        jpeg,
        width: picture.width(),
        height: picture.height(),
        gray,
        dpi,
    })
}

/// Objects 1 and 2 are the catalog and the list of pages. Each page then has
/// three: the page, its drawing and its picture.
pub fn write(sheets: &[Sheet]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut places = Vec::new();
    let mut object = |out: &mut Vec<u8>, body: &str, stream: Option<&[u8]>| {
        places.push(out.len());
        let number = places.len();
        out.extend(format!("{number} 0 obj\n{body}\n").bytes());
        if let Some(stream) = stream {
            out.extend(b"stream\n");
            out.extend(stream);
            out.extend(b"\nendstream\n");
        }
        out.extend(b"endobj\n");
    };
    object(&mut out, "<< /Type /Catalog /Pages 2 0 R >>", None);
    let pages: Vec<_> = (0..sheets.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect();
    let list = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        pages.join(" "),
        sheets.len()
    );
    object(&mut out, &list, None);
    for (index, sheet) in sheets.iter().enumerate() {
        let first = 3 + index * 3;
        let points = |pixels: u32| pixels as f32 * 72. / sheet.dpi.max(1) as f32;
        let (width, height) = (points(sheet.width), points(sheet.height));
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width:.2} {height:.2}] \
             /Resources << /XObject << /P {} 0 R >> >> /Contents {} 0 R >>",
            first + 2,
            first + 1
        );
        object(&mut out, &page, None);
        let drawing = format!("q {width:.2} 0 0 {height:.2} 0 0 cm /P Do Q");
        let head = format!("<< /Length {} >>", drawing.len());
        object(&mut out, &head, Some(drawing.as_bytes()));
        let color = if sheet.gray { "Gray" } else { "RGB" };
        let head = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} \
             /ColorSpace /Device{color} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>",
            sheet.width,
            sheet.height,
            sheet.jpeg.len()
        );
        object(&mut out, &head, Some(&sheet.jpeg));
    }
    let table = out.len();
    let count = places.len() + 1;
    out.extend(format!("xref\n0 {count}\n0000000000 65535 f \n").bytes());
    for place in places {
        out.extend(format!("{place:010} 00000 n \n").bytes());
    }
    out.extend(
        format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n").bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(gray: bool) -> Vec<u8> {
        let picture = if gray {
            image::DynamicImage::new_luma8(100, 200)
        } else {
            image::DynamicImage::new_rgb8(100, 200)
        };
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn find(all: &[u8], part: &str) -> Option<usize> {
        all.windows(part.len()).position(|w| w == part.as_bytes())
    }

    #[test]
    fn the_table_points_at_every_object() {
        let sheets = [
            sheet(&png(true), 100).unwrap(),
            sheet(&png(false), 50).unwrap(),
        ];
        let file = write(&sheets);
        let text = String::from_utf8_lossy(&file);
        let start = text.rsplit("startxref\n").next().unwrap();
        let table: usize = start.lines().next().unwrap().parse().unwrap();
        assert!(file[table..].starts_with(b"xref\n0 9\n"));
        let lines = std::str::from_utf8(&file[table..]).unwrap().lines();
        let places: Vec<usize> = lines
            .skip(3)
            .take(8)
            .map(|line| line[..10].parse().unwrap())
            .collect();
        for (index, place) in places.iter().enumerate() {
            let head = format!("{} 0 obj\n", index + 1);
            assert!(file[*place..].starts_with(head.as_bytes()), "{head}");
        }
        assert!(find(&file, "/Count 2").is_some());
        assert!(find(&file, "/MediaBox [0 0 72.00 144.00]").is_some());
        assert!(find(&file, "/DeviceGray").is_some());
        assert!(find(&file, "/DeviceRGB").is_some());
        // The stream of a picture is exactly as long as it says.
        let head = format!("/Length {} >>\nstream\n", sheets[0].jpeg.len());
        let data = find(&file, &head).unwrap() + head.len();
        assert!(file[data..].starts_with(&sheets[0].jpeg));
        assert!(file[data + sheets[0].jpeg.len()..].starts_with(b"\nendstream"));
    }

    #[test]
    fn a_broken_picture_is_not_a_page() {
        assert!(sheet(b"not a picture", 100).is_err());
        assert!(sheet(&png(true)[..20], 100).is_err());
    }
}

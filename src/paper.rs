//! Portable vector PDF output. Uses only lopdf (no renderer DLL or native fonts).
use lopdf::{
    Document, Encoding, Object, Stream,
    content::{Content, Operation},
    dictionary,
};

#[derive(Default)]
pub(crate) struct Canvas {
    ops: Vec<Operation>,
    missing: Option<char>,
}

impl Canvas {
    pub fn op(&mut self, name: &str, args: Vec<Object>) {
        self.ops.push(Operation::new(name, args));
    }

    pub fn text(&mut self, text: &str, x: f32, y: f32, size: f32, bold: bool) {
        let encoding = Encoding::SimpleEncoding(b"WinAnsiEncoding");
        let bytes = encoding.string_to_bytes(text);
        if bytes.len() != text.chars().count() {
            self.missing = text
                .chars()
                .find(|c| encoding.string_to_bytes(&c.to_string()).is_empty());
        }
        self.op("BT", vec![]);
        self.op(
            "Tf",
            vec![if bold { "F2" } else { "F1" }.into(), size.into()],
        );
        self.op("Td", vec![x.into(), y.into()]);
        self.op("Tj", vec![Object::string_literal(bytes)]);
        self.op("ET", vec![]);
    }
}

pub(crate) fn render(pages: Vec<Canvas>, width: f32, height: f32) -> Result<Vec<u8>, String> {
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let mut fonts = lopdf::Dictionary::new();
    for (key, font) in [("F1", "Helvetica"), ("F2", "Helvetica-Bold")] {
        let id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => font,
            "Encoding" => "WinAnsiEncoding",
        });
        fonts.set(key, id);
    }
    let resources = doc.add_object(dictionary! { "Font" => fonts });
    let mut kids = Vec::new();
    for canvas in pages {
        if let Some(c) = canvas.missing {
            return Err(format!(
                "built-in PDF font cannot render U+{:04X}; use WinAnsi text",
                c as u32
            ));
        }
        let bytes = Content {
            operations: canvas.ops,
        }
        .encode()
        .map_err(|e| e.to_string())?;
        let stream = doc.add_object(Stream::new(dictionary! {}, bytes));
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => root, "Contents" => stream,
            "Resources" => resources,
            "MediaBox" => vec![0.into(), 0.into(), width.into(), height.into()],
        });
        kids.push(Object::Reference(page));
    }
    doc.objects.insert(
        root,
        dictionary! {
            "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids,
        }
        .into(),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", catalog);
    let mut result = Vec::new();
    doc.save_to(&mut result).map_err(|e| e.to_string())?;
    Ok(result)
}

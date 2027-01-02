use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::io::Write as _;

use allsorts::binary::read::ReadScope;
use allsorts::font::read_cmap_subtable;
use allsorts::font_data::FontData;
use allsorts::subset::{CmapTarget, SubsetProfile, subset, whole_font};
use allsorts::tables::os2::Os2;
use allsorts::tables::{FontTableProvider, HeadTable, HheaTable, HmtxTable, MaxpTable, NameTable};
use allsorts::tag;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use lopdf::{
    Dictionary as LoDictionary, Document, Object, ObjectId, Stream as LoStream, StringFormat,
};

use crate::error::PdfError;
use crate::helpers::{build_encryption_state, generate_pdf_owner_password, needs_cjk_fallback};

const A4_WIDTH_PT: f32 = 595.276;
const A4_HEIGHT_PT: f32 = 841.890;
const MM_TO_PT: f32 = 72.0 / 25.4;

fn deflate_bytes(data: &[u8]) -> Result<Vec<u8>, PdfError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(data)
        .map_err(|e| PdfError::Encryption(format!("Deflate compression error: {e}")))?;
    encoder
        .finish()
        .map_err(|e| PdfError::Encryption(format!("Deflate finish error: {e}")))
}

fn precompressed_stream(mut dict: LoDictionary, compressed: Vec<u8>) -> LoStream {
    dict.set("Filter", Object::Name("FlateDecode".into()));
    LoStream::new(dict, compressed).with_compression(false)
}

fn compressed_stream(dict: LoDictionary, raw: &[u8]) -> Result<LoStream, PdfError> {
    Ok(precompressed_stream(dict, deflate_bytes(raw)?))
}

fn sanitize_ps_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    if cleaned.is_empty() {
        "EmbeddedFont".to_string()
    } else {
        cleaned
    }
}

/// Parsed TrueType / OpenType font metrics + Unicode cmap cached for reuse.
pub struct ParsedFont {
    bytes: Cow<'static, [u8]>,
    units_per_em: u16,
    ascent: i16,
    descent: i16,
    cap_height: i16,
    italic_angle: i64,
    stem_v: i64,
    bbox: [i16; 4],
    postscript_name: String,
    cmap: HashMap<u32, u16>,
    widths: Vec<u16>,
}

impl ParsedFont {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PdfError> {
        Self::from_cow(Cow::Owned(bytes.to_vec()))
    }

    pub fn from_static(bytes: &'static [u8]) -> Result<Self, PdfError> {
        Self::from_cow(Cow::Borrowed(bytes))
    }

    fn from_cow(bytes: Cow<'static, [u8]>) -> Result<Self, PdfError> {
        // Extract single face bytes when given a TrueType Collection (.ttc).
        let stored_bytes: Cow<'static, [u8]> = if bytes.get(..4) == Some(b"ttcf") {
            let scope = ReadScope::new(&bytes);
            let font_file = scope
                .read::<FontData<'_>>()
                .map_err(|e| PdfError::FontParse(format!("Invalid font collection: {e}")))?;
            let provider = font_file
                .table_provider(0)
                .map_err(|e| PdfError::FontParse(format!("Missing collection face 0: {e}")))?;
            let tags = provider
                .table_tags()
                .ok_or_else(|| PdfError::FontParse("Missing table tags in collection".into()))?;
            let owned_face = whole_font(&provider, &tags)
                .map_err(|e| PdfError::FontParse(format!("Failed to unpack collection: {e}")))?;
            Cow::Owned(owned_face)
        } else {
            bytes
        };

        let (
            units_per_em,
            ascent,
            descent,
            cap_height,
            italic_angle,
            stem_v,
            bbox,
            postscript_name,
            cmap,
            widths,
        ) = {
            let font_file = ReadScope::new(&stored_bytes)
                .read::<FontData<'_>>()
                .map_err(|e| PdfError::FontParse(format!("Invalid font header: {e}")))?;
            let provider = font_file
                .table_provider(0)
                .map_err(|e| PdfError::FontParse(format!("Invalid font face: {e}")))?;

            let head_data = provider
                .read_table_data(tag::HEAD)
                .map_err(|e| PdfError::FontParse(format!("Missing head table: {e}")))?;
            let head = ReadScope::new(&head_data)
                .read::<HeadTable>()
                .map_err(|e| PdfError::FontParse(format!("Invalid head table: {e}")))?;

            let maxp_data = provider
                .read_table_data(tag::MAXP)
                .map_err(|e| PdfError::FontParse(format!("Missing maxp table: {e}")))?;
            let maxp = ReadScope::new(&maxp_data)
                .read::<MaxpTable>()
                .map_err(|e| PdfError::FontParse(format!("Invalid maxp table: {e}")))?;

            let hhea_data = provider
                .read_table_data(tag::HHEA)
                .map_err(|e| PdfError::FontParse(format!("Missing hhea table: {e}")))?;
            let hhea = ReadScope::new(&hhea_data)
                .read::<HheaTable>()
                .map_err(|e| PdfError::FontParse(format!("Invalid hhea table: {e}")))?;

            let mut cmap = HashMap::new();
            if let Ok(cmap_data) = provider.read_table_data(tag::CMAP)
                && let Ok(cmap_table) =
                    ReadScope::new(&cmap_data).read::<allsorts::tables::cmap::Cmap<'_>>()
                && let Ok(Some((_enc, subtable))) = read_cmap_subtable(&cmap_table)
            {
                let _ = subtable.mappings_fn(|cp, gid| {
                    cmap.entry(cp).or_insert(gid);
                });
            }

            let num_glyphs = usize::from(maxp.num_glyphs);
            let mut widths = vec![0u16; num_glyphs];
            if let Ok(hmtx_data) = provider.read_table_data(tag::HMTX)
                && let Ok(hmtx) = ReadScope::new(&hmtx_data)
                    .read_dep::<HmtxTable<'_>>((num_glyphs, usize::from(hhea.num_h_metrics)))
            {
                for gid in 0..maxp.num_glyphs {
                    if let Ok(adv) = hmtx.horizontal_advance(gid) {
                        widths[usize::from(gid)] = adv;
                    }
                }
            }

            let postscript_name = provider
                .read_table_data(tag::NAME)
                .ok()
                .and_then(|d| {
                    let nt = ReadScope::new(&d).read::<NameTable<'_>>().ok()?;
                    nt.string_for_id(NameTable::POSTSCRIPT_NAME)
                        .or_else(|| nt.string_for_id(NameTable::FULL_FONT_NAME))
                })
                .map(|s| sanitize_ps_name(&s))
                .unwrap_or_else(|| "EmbeddedFont".to_string());

            let (cap_height, stem_v) = provider
                .read_table_data(tag::OS_2)
                .ok()
                .and_then(|d| ReadScope::new(&d).read_dep::<Os2>(d.len()).ok())
                .map(|os2| {
                    let cap = os2
                        .version2to4
                        .as_ref()
                        .map(|v2| v2.s_cap_height)
                        .unwrap_or(hhea.ascender);
                    let stem = if os2.us_weight_class == 0 {
                        80
                    } else {
                        50 + ((os2.us_weight_class as f32 / 65.0).powi(2)).round() as i64
                    };
                    (cap, stem)
                })
                .unwrap_or((hhea.ascender, 80));

            let italic_angle = if hhea.caret_slope_rise == 0 {
                0
            } else {
                (-(hhea.caret_slope_run as f32)
                    .atan2(hhea.caret_slope_rise as f32)
                    .to_degrees())
                .round() as i64
            };

            (
                head.units_per_em.max(1),
                hhea.ascender,
                hhea.descender,
                cap_height,
                italic_angle,
                stem_v,
                [head.x_min, head.y_min, head.x_max, head.y_max],
                postscript_name,
                cmap,
                widths,
            )
        };

        Ok(Self {
            bytes: stored_bytes,
            units_per_em,
            ascent,
            descent,
            cap_height,
            italic_angle,
            stem_v,
            bbox,
            postscript_name,
            cmap,
            widths,
        })
    }

    pub fn glyph_id(&self, ch: char) -> u16 {
        *self.cmap.get(&(ch as u32)).unwrap_or(&0)
    }

    pub fn scaled_width(&self, orig_gid: u16) -> i64 {
        let raw = self.widths.get(usize::from(orig_gid)).copied().unwrap_or(0);
        ((raw as f32) * 1000.0 / (self.units_per_em as f32)).round() as i64
    }
}

/// Parsed font subset cache reusable across multiple PDF documents.
pub struct ParsedFontSet {
    pub regular: ParsedFont,
    pub bold: ParsedFont,
    pub cjk: Option<ParsedFont>,
    pub fail_on_missing_glyph: bool,
}

impl ParsedFontSet {
    pub fn from_bytes(regular: &[u8], bold: &[u8], cjk: Option<&[u8]>) -> Result<Self, PdfError> {
        let regular = ParsedFont::from_bytes(regular)?;
        let bold = ParsedFont::from_bytes(bold)?;
        let cjk = cjk.and_then(|bytes| ParsedFont::from_bytes(bytes).ok());
        Ok(Self {
            regular,
            bold,
            cjk,
            fail_on_missing_glyph: false,
        })
    }

    pub fn from_static(
        regular: &'static [u8],
        bold: &'static [u8],
        cjk: Option<&[u8]>,
    ) -> Result<Self, PdfError> {
        let regular = ParsedFont::from_static(regular)?;
        let bold = ParsedFont::from_static(bold)?;
        let cjk = cjk.and_then(|bytes| ParsedFont::from_bytes(bytes).ok());
        Ok(Self {
            regular,
            bold,
            cjk,
            fail_on_missing_glyph: false,
        })
    }

    pub fn with_strict_glyphs(mut self, strict: bool) -> Self {
        self.fail_on_missing_glyph = strict;
        self
    }

    fn slot_ref(&self, slot: FontSlot) -> &ParsedFont {
        match slot {
            FontSlot::Regular => &self.regular,
            FontSlot::Bold => &self.bold,
            FontSlot::Cjk => self.cjk.as_ref().unwrap_or(&self.regular),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FontSlot {
    Regular,
    Bold,
    Cjk,
}

impl FontSlot {
    pub fn pick(has_cjk: bool, text: &str, bold: bool) -> Self {
        if has_cjk && text.chars().any(needs_cjk_fallback) {
            Self::Cjk
        } else if bold {
            Self::Bold
        } else {
            Self::Regular
        }
    }

    fn pdf_name(self) -> &'static str {
        match self {
            Self::Regular => "F0",
            Self::Bold => "F1",
            Self::Cjk => "F2",
        }
    }
}

#[derive(Debug, Clone)]
pub enum PageOp {
    Text {
        slot: FontSlot,
        size_pt: f32,
        x_mm: f32,
        y_mm: f32,
        text: String,
    },
    HLine {
        x1_mm: f32,
        x2_mm: f32,
        y_mm: f32,
    },
    Logo {
        x_mm: f32,
        y_mm: f32,
        w_mm: f32,
        h_mm: f32,
    },
}

enum DecodedImage {
    Jpeg {
        width: usize,
        height: usize,
        color_space: &'static str,
        raw_bytes: Vec<u8>,
    },
    Png {
        width: usize,
        height: usize,
        rgb_bytes: Vec<u8>,
        alpha_bytes: Option<Vec<u8>>,
    },
}

impl DecodedImage {
    fn dimensions(&self) -> (usize, usize) {
        match self {
            Self::Jpeg { width, height, .. } | Self::Png { width, height, .. } => (*width, *height),
        }
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
            Self::decode_png(bytes)
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Self::decode_jpeg_header(bytes)
        } else {
            None
        }
    }

    fn decode_jpeg_header(bytes: &[u8]) -> Option<Self> {
        let mut i = 2usize;
        while i + 3 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xD8 || marker == 0xD9 || marker == 0x00 || (0xD0..=0xD7).contains(&marker)
            {
                continue;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let seg_len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
            if seg_len < 2 || i + seg_len > bytes.len() {
                break;
            }
            // SOF0 / SOF1 / SOF2 contain precision, height, width, component count.
            if matches!(marker, 0xC0..=0xC2) && seg_len >= 8 {
                let height = usize::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
                let width = usize::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                let components = bytes[i + 7];
                let color_space = match components {
                    1 => "DeviceGray",
                    3 => "DeviceRGB",
                    4 => "DeviceCMYK",
                    _ => return None,
                };
                if width > 0 && height > 0 {
                    return Some(Self::Jpeg {
                        width,
                        height,
                        color_space,
                        raw_bytes: bytes.to_vec(),
                    });
                }
                return None;
            }
            i += seg_len;
        }
        None
    }

    fn decode_png(bytes: &[u8]) -> Option<Self> {
        use png::{ColorType, Decoder, Transformations};

        let mut decoder = Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
        let mut reader = decoder.read_info().ok()?;
        let buf_len = reader.output_buffer_size()?;
        let mut buf = vec![0u8; buf_len];
        let info = reader.next_frame(&mut buf).ok()?;
        let data = &buf[..info.buffer_size()];
        let width = usize::try_from(info.width).ok()?;
        let height = usize::try_from(info.height).ok()?;
        if width == 0 || height == 0 {
            return None;
        }

        match info.color_type {
            ColorType::Rgb => Some(Self::Png {
                width,
                height,
                rgb_bytes: data.to_vec(),
                alpha_bytes: None,
            }),
            ColorType::Rgba => {
                let mut rgb = Vec::with_capacity(width * height * 3);
                let mut alpha = Vec::with_capacity(width * height);
                for &[r, g, b, a] in data.as_chunks::<4>().0 {
                    rgb.extend_from_slice(&[r, g, b]);
                    alpha.push(a);
                }
                Some(Self::Png {
                    width,
                    height,
                    rgb_bytes: rgb,
                    alpha_bytes: Some(alpha),
                })
            }
            ColorType::Grayscale => {
                let mut rgb = Vec::with_capacity(width * height * 3);
                for &g in data {
                    rgb.extend_from_slice(&[g, g, g]);
                }
                Some(Self::Png {
                    width,
                    height,
                    rgb_bytes: rgb,
                    alpha_bytes: None,
                })
            }
            ColorType::GrayscaleAlpha => {
                let mut rgb = Vec::with_capacity(width * height * 3);
                let mut alpha = Vec::with_capacity(width * height);
                for &[g, a] in data.as_chunks::<2>().0 {
                    rgb.extend_from_slice(&[g, g, g]);
                    alpha.push(a);
                }
                Some(Self::Png {
                    width,
                    height,
                    rgb_bytes: rgb,
                    alpha_bytes: Some(alpha),
                })
            }
            ColorType::Indexed => None,
        }
    }
}

struct PreparedFont {
    slot: FontSlot,
    gid_map: HashMap<u16, u16>,
    subset_bytes: Vec<u8>,
    was_subset: bool,
    widths_rle: Vec<Object>,
    to_unicode_cmap: String,
    face_name: String,
}

fn prepare_font(slot: FontSlot, font: &ParsedFont, used: &BTreeMap<u16, char>) -> PreparedFont {
    let ids: Vec<u16> = std::iter::once(0u16)
        .chain(used.keys().copied().filter(|g| *g != 0))
        .collect();

    let subset_result = ReadScope::new(&font.bytes)
        .read::<FontData<'_>>()
        .ok()
        .and_then(|fd| fd.table_provider(0).ok())
        .and_then(|provider| {
            subset(&provider, &ids, &SubsetProfile::Pdf, CmapTarget::Unicode).ok()
        });

    let (gid_map, subset_bytes, was_subset, coded_chars) = match subset_result {
        Some(bytes) if !bytes.is_empty() => {
            let mut map = HashMap::with_capacity(ids.len());
            let mut entries = Vec::with_capacity(ids.len());
            for (new_gid_usize, &orig_gid) in ids.iter().enumerate() {
                let new_gid = new_gid_usize as u16;
                map.insert(orig_gid, new_gid);
                if let Some(&ch) = used.get(&orig_gid) {
                    entries.push((new_gid, orig_gid, ch));
                }
            }
            (map, bytes, true, entries)
        }
        _ => {
            let mut map = HashMap::with_capacity(used.len());
            let mut entries = Vec::with_capacity(used.len());
            for (&orig_gid, &ch) in used {
                map.insert(orig_gid, orig_gid);
                entries.push((orig_gid, orig_gid, ch));
            }
            (map, font.bytes.to_vec(), false, entries)
        }
    };

    let widths_rle = build_widths_array(font, &coded_chars);
    let to_unicode_cmap = build_to_unicode_cmap(&font.postscript_name, &coded_chars);
    let face_name = if was_subset {
        let tag = match slot {
            FontSlot::Regular => "PMLREG",
            FontSlot::Bold => "PMLBLD",
            FontSlot::Cjk => "PMLCJK",
        };
        format!("{tag}+{}", font.postscript_name)
    } else {
        font.postscript_name.clone()
    };

    PreparedFont {
        slot,
        gid_map,
        subset_bytes,
        was_subset,
        widths_rle,
        to_unicode_cmap,
        face_name,
    }
}

fn build_widths_array(font: &ParsedFont, entries: &[(u16, u16, char)]) -> Vec<Object> {
    let mut widths_list = Vec::new();
    let mut low = 0u16;
    let mut high = 0u16;
    let mut run: Vec<i64> = Vec::new();

    for &(code, orig_gid, _) in entries {
        let w = font.scaled_width(orig_gid);
        if run.is_empty() {
            low = code;
            high = code;
            run.push(w);
        } else if high.checked_add(1) == Some(code) {
            high = code;
            run.push(w);
        } else {
            widths_list.push(Object::Integer(i64::from(low)));
            widths_list.push(Object::Array(
                run.iter().map(|&v| Object::Integer(v)).collect(),
            ));
            low = code;
            high = code;
            run = vec![w];
        }
    }
    if !run.is_empty() {
        widths_list.push(Object::Integer(i64::from(low)));
        widths_list.push(Object::Array(
            run.iter().map(|&v| Object::Integer(v)).collect(),
        ));
    }
    widths_list
}

fn build_to_unicode_cmap(font_name: &str, entries: &[(u16, u16, char)]) -> String {
    let mut cmap = format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (FontSpecific) /Ordering ({font_name}) /Supplement 0 >> def\n\
         /CMapName /FontSpecific-{font_name} def\n\
         /CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n"
    );

    for chunk in entries.chunks(100) {
        let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
        for &(cid, _, ch) in chunk {
            let mut buf = [0u16; 2];
            let units = ch.encode_utf16(&mut buf);
            let _ = write!(cmap, "<{cid:04X}> <");
            for u in units {
                let _ = write!(cmap, "{u:04X}");
            }
            cmap.push_str(">\n");
        }
        cmap.push_str("endbfchar\n");
    }

    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    cmap
}

struct PrecompressedFont {
    slot: FontSlot,
    gid_map: HashMap<u16, u16>,
    raw_font_len: usize,
    compressed_font_stream: Vec<u8>,
    was_subset: bool,
    widths_rle: Vec<Object>,
    compressed_tounicode_stream: Vec<u8>,
    face_name: String,
}

pub struct BatchFontCache {
    fonts: BTreeMap<FontSlot, PrecompressedFont>,
}

impl BatchFontCache {
    pub fn build(
        used_gids: &BTreeMap<FontSlot, BTreeMap<u16, char>>,
        font_set: &ParsedFontSet,
    ) -> Result<Self, PdfError> {
        let mut fonts = BTreeMap::new();
        for (&slot, used) in used_gids {
            let font = font_set.slot_ref(slot);
            let prep = prepare_font(slot, font, used);
            let raw_font_len = prep.subset_bytes.len();
            let compressed_font_stream = deflate_bytes(&prep.subset_bytes)?;
            let compressed_tounicode_stream = deflate_bytes(prep.to_unicode_cmap.as_bytes())?;
            fonts.insert(
                slot,
                PrecompressedFont {
                    slot,
                    gid_map: prep.gid_map,
                    raw_font_len,
                    compressed_font_stream,
                    was_subset: prep.was_subset,
                    widths_rle: prep.widths_rle,
                    compressed_tounicode_stream,
                    face_name: prep.face_name,
                },
            );
        }
        Ok(Self { fonts })
    }
}

fn add_precompressed_font_object(
    doc: &mut Document,
    font: &ParsedFont,
    prep: &PrecompressedFont,
) -> ObjectId {
    let mut ff_dict = LoDictionary::new();
    ff_dict.set("Length1", Object::Integer(prep.raw_font_len as i64));
    let font_file_id = doc.add_object(precompressed_stream(
        ff_dict,
        prep.compressed_font_stream.clone(),
    ));

    add_font_descriptor_and_type0(
        doc,
        font,
        prep.was_subset,
        &prep.face_name,
        font_file_id,
        prep.widths_rle.clone(),
        precompressed_stream(
            LoDictionary::new(),
            prep.compressed_tounicode_stream.clone(),
        ),
    )
}

fn add_font_descriptor_and_type0(
    doc: &mut Document,
    font: &ParsedFont,
    was_subset: bool,
    face_name: &str,
    font_file_id: ObjectId,
    widths_rle: Vec<Object>,
    to_unicode_stream: LoStream,
) -> ObjectId {
    let scale = 1000.0 / f32::from(font.units_per_em);
    let scale_i16 = |v: i16| (f32::from(v) * scale).round() as i64;
    let flags = 32_i64
        | if was_subset && font.italic_angle != 0 {
            64
        } else {
            0
        };

    let descriptor_id = doc.add_object(LoDictionary::from_iter(vec![
        ("Type", Object::Name("FontDescriptor".into())),
        ("FontName", Object::Name(face_name.as_bytes().to_vec())),
        ("Flags", Object::Integer(flags)),
        ("ItalicAngle", Object::Integer(font.italic_angle)),
        ("Ascent", Object::Integer(scale_i16(font.ascent))),
        ("Descent", Object::Integer(scale_i16(font.descent))),
        ("CapHeight", Object::Integer(scale_i16(font.cap_height))),
        ("StemV", Object::Integer(font.stem_v)),
        (
            "FontBBox",
            Object::Array(
                font.bbox
                    .iter()
                    .map(|&v| Object::Integer(scale_i16(v)))
                    .collect(),
            ),
        ),
        ("FontFile2", Object::Reference(font_file_id)),
    ]));

    let descendant_id = doc.add_object(LoDictionary::from_iter(vec![
        ("Type", Object::Name("Font".into())),
        ("Subtype", Object::Name("CIDFontType2".into())),
        ("BaseFont", Object::Name(face_name.as_bytes().to_vec())),
        (
            "CIDSystemInfo",
            Object::Dictionary(LoDictionary::from_iter(vec![
                (
                    "Registry",
                    Object::String(b"Adobe".to_vec(), StringFormat::Literal),
                ),
                (
                    "Ordering",
                    Object::String(b"Identity".to_vec(), StringFormat::Literal),
                ),
                ("Supplement", Object::Integer(0)),
            ])),
        ),
        ("FontDescriptor", Object::Reference(descriptor_id)),
        ("DW", Object::Integer(1000)),
        ("W", Object::Array(widths_rle)),
        ("CIDToGIDMap", Object::Name("Identity".into())),
    ]));

    let to_unicode_id = doc.add_object(to_unicode_stream);

    doc.add_object(LoDictionary::from_iter(vec![
        ("Type", Object::Name("Font".into())),
        ("Subtype", Object::Name("Type0".into())),
        ("BaseFont", Object::Name(face_name.as_bytes().to_vec())),
        ("Encoding", Object::Name("Identity-H".into())),
        (
            "DescendantFonts",
            Object::Array(vec![Object::Reference(descendant_id)]),
        ),
        ("ToUnicode", Object::Reference(to_unicode_id)),
    ]))
}

fn add_prepared_font_object(
    doc: &mut Document,
    font: &ParsedFont,
    prep: &PreparedFont,
) -> Result<ObjectId, PdfError> {
    let mut ff_dict = LoDictionary::new();
    ff_dict.set("Length1", Object::Integer(prep.subset_bytes.len() as i64));
    let font_file_id = doc.add_object(compressed_stream(ff_dict, &prep.subset_bytes)?);
    let to_unicode_stream =
        compressed_stream(LoDictionary::new(), prep.to_unicode_cmap.as_bytes())?;

    Ok(add_font_descriptor_and_type0(
        doc,
        font,
        prep.was_subset,
        &prep.face_name,
        font_file_id,
        prep.widths_rle.clone(),
        to_unicode_stream,
    ))
}

fn add_logo_xobject(doc: &mut Document, img: &DecodedImage) -> Result<ObjectId, PdfError> {
    match img {
        DecodedImage::Jpeg {
            width,
            height,
            color_space,
            raw_bytes,
        } => {
            let dict = LoDictionary::from_iter(vec![
                ("Type", Object::Name("XObject".into())),
                ("Subtype", Object::Name("Image".into())),
                ("Width", Object::Integer(*width as i64)),
                ("Height", Object::Integer(*height as i64)),
                ("ColorSpace", Object::Name(color_space.as_bytes().to_vec())),
                ("BitsPerComponent", Object::Integer(8)),
                ("Filter", Object::Name("DCTDecode".into())),
            ]);
            Ok(doc.add_object(LoStream::new(dict, raw_bytes.clone()).with_compression(false)))
        }
        DecodedImage::Png {
            width,
            height,
            rgb_bytes,
            alpha_bytes,
        } => {
            let smask_id = if let Some(alpha) = alpha_bytes {
                let smask_dict = LoDictionary::from_iter(vec![
                    ("Type", Object::Name("XObject".into())),
                    ("Subtype", Object::Name("Image".into())),
                    ("Width", Object::Integer(*width as i64)),
                    ("Height", Object::Integer(*height as i64)),
                    ("ColorSpace", Object::Name("DeviceGray".into())),
                    ("BitsPerComponent", Object::Integer(8)),
                ]);
                Some(doc.add_object(compressed_stream(smask_dict, alpha)?))
            } else {
                None
            };

            let mut dict = LoDictionary::from_iter(vec![
                ("Type", Object::Name("XObject".into())),
                ("Subtype", Object::Name("Image".into())),
                ("Width", Object::Integer(*width as i64)),
                ("Height", Object::Integer(*height as i64)),
                ("ColorSpace", Object::Name("DeviceRGB".into())),
                ("BitsPerComponent", Object::Integer(8)),
            ]);
            if let Some(smask) = smask_id {
                dict.set("SMask", Object::Reference(smask));
            }
            Ok(doc.add_object(compressed_stream(dict, rgb_bytes)?))
        }
    }
}

pub struct PdfDocBuilder {
    title: String,
    pages: Vec<Vec<PageOp>>,
    logo: Option<DecodedImage>,
}

impl PdfDocBuilder {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            pages: Vec::new(),
            logo: None,
        }
    }

    pub fn set_logo(&mut self, logo_bytes: Option<&[u8]>) -> Option<(usize, usize)> {
        let bytes = logo_bytes?;
        let decoded = DecodedImage::decode(bytes)?;
        let dims = decoded.dimensions();
        self.logo = Some(decoded);
        Some(dims)
    }

    pub fn push_page(&mut self, ops: Vec<PageOp>) {
        self.pages.push(ops);
    }

    pub fn push_pages(&mut self, pages: impl IntoIterator<Item = Vec<PageOp>>) {
        self.pages.extend(pages);
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    pub fn collect_used_gids(
        &self,
        font_set: &ParsedFontSet,
        used_gids: &mut BTreeMap<FontSlot, BTreeMap<u16, char>>,
    ) -> Result<(), PdfError> {
        for ops in &self.pages {
            for op in ops {
                if let PageOp::Text { slot, text, .. } = op {
                    let font = font_set.slot_ref(*slot);
                    let map = used_gids.entry(*slot).or_default();
                    for ch in text.chars() {
                        if ch.is_control() {
                            continue;
                        }
                        let gid = font.glyph_id(ch);
                        if font_set.fail_on_missing_glyph
                            && font_set.cjk.is_none()
                            && !ch.is_whitespace()
                            && ch != '\u{FFFD}'
                            && gid == 0
                        {
                            return Err(PdfError::UnsupportedGlyph(ch));
                        }
                        map.entry(gid).or_insert(ch);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn finish(
        self,
        font_set: &ParsedFontSet,
        user_password: Option<&str>,
    ) -> Result<Vec<u8>, PdfError> {
        self.finish_internal(font_set, None, user_password)
    }

    pub fn finish_with_cache(
        self,
        font_set: &ParsedFontSet,
        cache: &BatchFontCache,
        user_password: Option<&str>,
    ) -> Result<Vec<u8>, PdfError> {
        self.finish_internal(font_set, Some(cache), user_password)
    }

    fn finish_internal(
        self,
        font_set: &ParsedFontSet,
        batch_cache: Option<&BatchFontCache>,
        user_password: Option<&str>,
    ) -> Result<Vec<u8>, PdfError> {
        let mut used_gids: BTreeMap<FontSlot, BTreeMap<u16, char>> = BTreeMap::new();
        self.collect_used_gids(font_set, &mut used_gids)?;

        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();

        let mut font_resources = LoDictionary::new();
        let mut owned_gid_maps: BTreeMap<FontSlot, HashMap<u16, u16>> = BTreeMap::new();
        for (slot, used) in &used_gids {
            let font = font_set.slot_ref(*slot);
            if let Some(cached) = batch_cache.and_then(|c| c.fonts.get(slot)) {
                let font_id = add_precompressed_font_object(&mut doc, font, cached);
                font_resources.set(cached.slot.pdf_name(), Object::Reference(font_id));
            } else {
                let prep = prepare_font(*slot, font, used);
                let font_id = add_prepared_font_object(&mut doc, font, &prep)?;
                font_resources.set(prep.slot.pdf_name(), Object::Reference(font_id));
                owned_gid_maps.insert(*slot, prep.gid_map);
            }
        }

        let mut xobject_resources = LoDictionary::new();
        let has_logo_resource = if let Some(ref img) = self.logo {
            let img_id = add_logo_xobject(&mut doc, img)?;
            xobject_resources.set("Im0", Object::Reference(img_id));
            true
        } else {
            false
        };

        let mut resources_dict =
            LoDictionary::from_iter(vec![("Font", Object::Dictionary(font_resources))]);
        if has_logo_resource {
            resources_dict.set("XObject", Object::Dictionary(xobject_resources));
        }
        let resources_id = doc.add_object(resources_dict);

        let mut page_ids = Vec::with_capacity(self.pages.len());
        for ops in &self.pages {
            let mut stream_buf = String::with_capacity(ops.len() * 48);
            for op in ops {
                match op {
                    PageOp::Text {
                        slot,
                        size_pt,
                        x_mm,
                        y_mm,
                        text,
                    } => {
                        let font = font_set.slot_ref(*slot);
                        let gid_map = batch_cache
                            .and_then(|c| c.fonts.get(slot).map(|p| &p.gid_map))
                            .or_else(|| owned_gid_maps.get(slot));
                        let x_pt = x_mm * MM_TO_PT;
                        let y_pt = y_mm * MM_TO_PT;
                        let _ = write!(
                            stream_buf,
                            "BT /{} {:.2} Tf 1 0 0 1 {:.3} {:.3} Tm <",
                            slot.pdf_name(),
                            size_pt,
                            x_pt,
                            y_pt
                        );
                        for ch in text.chars() {
                            let orig_gid = font.glyph_id(ch);
                            let out_gid = gid_map
                                .and_then(|m| m.get(&orig_gid).copied())
                                .unwrap_or(orig_gid);
                            let _ = write!(stream_buf, "{out_gid:04X}");
                        }
                        stream_buf.push_str("> Tj ET\n");
                    }
                    PageOp::HLine { x1_mm, x2_mm, y_mm } => {
                        let x1_pt = x1_mm * MM_TO_PT;
                        let x2_pt = x2_mm * MM_TO_PT;
                        let y_pt = y_mm * MM_TO_PT;
                        let _ = writeln!(
                            stream_buf,
                            "q 0.7 G 0.5 w {x1_pt:.3} {y_pt:.3} m {x2_pt:.3} {y_pt:.3} l S Q"
                        );
                    }
                    PageOp::Logo {
                        x_mm,
                        y_mm,
                        w_mm,
                        h_mm,
                    } if has_logo_resource => {
                        let x_pt = x_mm * MM_TO_PT;
                        let y_pt = y_mm * MM_TO_PT;
                        let w_pt = w_mm * MM_TO_PT;
                        let h_pt = h_mm * MM_TO_PT;
                        let _ = writeln!(
                            stream_buf,
                            "q {w_pt:.3} 0 0 {h_pt:.3} {x_pt:.3} {y_pt:.3} cm /Im0 Do Q"
                        );
                    }
                    PageOp::Logo { .. } => {}
                }
            }

            let content_id = doc.add_object(compressed_stream(
                LoDictionary::new(),
                stream_buf.as_bytes(),
            )?);
            let page_id = doc.add_object(LoDictionary::from_iter(vec![
                ("Type", Object::Name("Page".into())),
                ("Parent", Object::Reference(pages_id)),
                (
                    "MediaBox",
                    Object::Array(vec![
                        Object::Integer(0),
                        Object::Integer(0),
                        Object::Real(A4_WIDTH_PT.into()),
                        Object::Real(A4_HEIGHT_PT.into()),
                    ]),
                ),
                ("Resources", Object::Reference(resources_id)),
                ("Contents", Object::Reference(content_id)),
            ]));
            page_ids.push(Object::Reference(page_id));
        }

        doc.objects.insert(
            pages_id,
            Object::Dictionary(LoDictionary::from_iter(vec![
                ("Type", Object::Name("Pages".into())),
                ("Count", Object::Integer(page_ids.len() as i64)),
                ("Kids", Object::Array(page_ids)),
            ])),
        );

        let info_id = doc.add_object(LoDictionary::from_iter(vec![
            (
                "Title",
                Object::String(self.title.into_bytes(), StringFormat::Literal),
            ),
            (
                "Producer",
                Object::String(b"PayrollMY".to_vec(), StringFormat::Literal),
            ),
        ]));

        let catalog_id = doc.add_object(LoDictionary::from_iter(vec![
            ("Type", Object::Name("Catalog".into())),
            ("Pages", Object::Reference(pages_id)),
        ]));
        doc.trailer.set("Root", Object::Reference(catalog_id));
        doc.trailer.set("Info", Object::Reference(info_id));

        let mut trailer_id = [0u8; 16];
        getrandom::fill(&mut trailer_id)
            .map_err(|e| PdfError::Rng(format!("Failed to generate PDF ID: {e}")))?;
        doc.trailer.set(
            "ID",
            Object::Array(vec![
                Object::String(trailer_id.to_vec(), StringFormat::Hexadecimal),
                Object::String(trailer_id.to_vec(), StringFormat::Hexadecimal),
            ]),
        );

        if let Some(pw) = user_password.map(str::trim).filter(|s| !s.is_empty()) {
            let owner_pw = generate_pdf_owner_password()?;
            let mut file_key = [0u8; 32];
            let state = build_encryption_state(&mut file_key, pw, &owner_pw)?;
            doc.encrypt(&state)
                .map_err(|e| PdfError::Encryption(format!("PDF encryption error: {e}")))?;
        }

        let mut out = Vec::new();
        doc.save_to(&mut out)
            .map_err(|e| PdfError::Encryption(format!("PDF save error: {e}")))?;
        Ok(out)
    }
}

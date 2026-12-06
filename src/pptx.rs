use crate::color::{accent_color, code_surface_color, contrasting_text_color, muted_text_color};
use crate::deck::{Deck, HorizontalAlign, VerticalAlign};
use crate::markdown::{parse_blocks, SlideBlock, Span};
use eframe::egui::Color32;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const SLIDE_W_EMU: i64 = 12_192_000; // 13.333 in (16:9)
const SLIDE_H_EMU: i64 = 6_858_000; // 7.5 in (16:9)
const MARGIN_X_EMU: i64 = 762_000; // ~0.83 in
const MARGIN_Y_EMU: i64 = 609_600; // ~0.67 in
const CONTENT_W_EMU: i64 = SLIDE_W_EMU - 2 * MARGIN_X_EMU;
const CONTENT_H_EMU: i64 = SLIDE_H_EMU - 2 * MARGIN_Y_EMU;
const CODE_GAP_EMU: i64 = 152_400; // ~0.17 in

/// Builds a 16:9 `.pptx` (OOXML PresentationML) archive in memory from `deck`.
pub fn build_pptx_bytes(deck: &Deck) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buf);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let slide_count = deck.slides.len().max(1);

    write_zip_entry(&mut zip, "[Content_Types].xml", &content_types_xml(slide_count), opts)?;
    write_zip_entry(&mut zip, "_rels/.rels", ROOT_RELS_XML, opts)?;
    write_zip_entry(&mut zip, "ppt/presentation.xml", &presentation_xml(slide_count), opts)?;
    write_zip_entry(
        &mut zip,
        "ppt/_rels/presentation.xml.rels",
        &presentation_rels_xml(slide_count),
        opts,
    )?;
    write_zip_entry(&mut zip, "ppt/theme/theme1.xml", THEME_XML, opts)?;
    write_zip_entry(
        &mut zip,
        "ppt/slideMasters/slideMaster1.xml",
        SLIDE_MASTER_XML,
        opts,
    )?;
    write_zip_entry(
        &mut zip,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        SLIDE_MASTER_RELS_XML,
        opts,
    )?;
    write_zip_entry(
        &mut zip,
        "ppt/slideLayouts/slideLayout1.xml",
        SLIDE_LAYOUT_XML,
        opts,
    )?;
    write_zip_entry(
        &mut zip,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        SLIDE_LAYOUT_RELS_XML,
        opts,
    )?;

    let bg = deck.metadata.background_color();
    for idx in 0..slide_count {
        let slide_num = idx + 1;
        let md = deck.slides.get(idx).map(|s| s.markdown.as_str()).unwrap_or("");
        let (slide_xml, rels_xml) = build_slide_xml(
            md,
            bg,
            deck.metadata.align,
            deck.metadata.valign,
        );
        write_zip_entry(
            &mut zip,
            &format!("ppt/slides/slide{slide_num}.xml"),
            &slide_xml,
            opts,
        )?;
        write_zip_entry(
            &mut zip,
            &format!("ppt/slides/_rels/slide{slide_num}.xml.rels"),
            &rels_xml,
            opts,
        )?;
    }

    zip.finish().map_err(|e| format!("Failed to finalize pptx zip: {e}"))?;
    Ok(buf.into_inner())
}

/// Exports `deck` to a `.pptx` file at `path`.
pub fn export_deck_to_pptx(deck: &Deck, path: &Path) -> Result<(), String> {
    let bytes = build_pptx_bytes(deck)?;
    std::fs::write(path, bytes).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

fn write_zip_entry<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    content: &str,
    opts: SimpleFileOptions,
) -> Result<(), String> {
    zip.start_file(name, opts)
        .map_err(|e| format!("Failed to start zip entry {name}: {e}"))?;
    zip.write_all(content.as_bytes())
        .map_err(|e| format!("Failed to write zip entry {name}: {e}"))
}

fn hex_rgb(c: Color32) -> String {
    format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// Alpha-blends `fg` over `bg` so solid fills in PPTX match Represent's translucent surfaces.
fn blend_over(fg: Color32, bg: Color32) -> Color32 {
    let a = fg.a() as f32 / 255.0;
    let inv = 1.0 - a;
    Color32::from_rgb(
        (fg.r() as f32 * a + bg.r() as f32 * inv).round() as u8,
        (fg.g() as f32 * a + bg.g() as f32 * inv).round() as u8,
        (fg.b() as f32 * a + bg.b() as f32 * inv).round() as u8,
    )
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn pptx_halign(align: HorizontalAlign) -> &'static str {
    match align {
        HorizontalAlign::Left => "l",
        HorizontalAlign::Center => "ctr",
        HorizontalAlign::Right => "r",
    }
}

fn pptx_valign(valign: VerticalAlign) -> &'static str {
    match valign {
        VerticalAlign::Top => "t",
        VerticalAlign::Center => "ctr",
        VerticalAlign::Bottom => "b",
    }
}

fn build_slide_xml(
    slide_md: &str,
    bg: Color32,
    halign: HorizontalAlign,
    valign: VerticalAlign,
) -> (String, String) {
    let blocks = parse_blocks(slide_md);
    let fg = contrasting_text_color(bg);
    let muted = muted_text_color(bg);
    let accent = accent_color(bg);
    let code_bg = blend_over(code_surface_color(bg), bg);

    enum LayoutItem<'a> {
        TextGroup {
            paragraphs: String,
            est_h: i64,
        },
        CodeBox {
            lang: &'a str,
            code: &'a str,
            est_h: i64,
        },
    }

    let mut items: Vec<LayoutItem<'_>> = Vec::new();
    let mut cur_paras = String::new();
    let mut cur_text_h: i64 = 0;
    let mut hlinks: Vec<String> = Vec::new();

    let flush_text = |items: &mut Vec<LayoutItem<'_>>, paras: &mut String, h: &mut i64| {
        if !paras.is_empty() {
            items.push(LayoutItem::TextGroup {
                paragraphs: std::mem::take(paras),
                est_h: *h,
            });
            *h = 0;
        }
    };

    for block in &blocks {
        match block {
            SlideBlock::Heading { level, spans } => {
                let sz_pt = match level {
                    1 => 4200,
                    2 => 3200,
                    3 => 2400,
                    _ => 2100,
                };
                cur_text_h += estimate_para_height_emu(spans, sz_pt, 0);
                cur_paras.push_str(&render_paragraph(
                    spans,
                    sz_pt,
                    true,
                    false,
                    0,
                    None,
                    pptx_halign(halign),
                    fg,
                    accent,
                    &mut hlinks,
                ));
            }
            SlideBlock::Paragraph { spans } => {
                cur_text_h += estimate_para_height_emu(spans, 2000, 0);
                cur_paras.push_str(&render_paragraph(
                    spans,
                    2000,
                    false,
                    false,
                    0,
                    None,
                    pptx_halign(halign),
                    fg,
                    accent,
                    &mut hlinks,
                ));
            }
            SlideBlock::ListItem {
                ordered_index,
                depth,
                spans,
            } => {
                let indent_emu = (*depth as i64) * 342_900 + 228_600;
                let bullet = match ordered_index {
                    Some(_) => BulletKind::Ordered,
                    None => BulletKind::Unordered,
                };
                cur_text_h += estimate_para_height_emu(spans, 2000, indent_emu);
                cur_paras.push_str(&render_paragraph(
                    spans,
                    2000,
                    false,
                    false,
                    indent_emu,
                    Some(bullet),
                    "l",
                    fg,
                    accent,
                    &mut hlinks,
                ));
            }
            SlideBlock::BlockQuote { spans } => {
                cur_text_h += estimate_para_height_emu(spans, 1900, 342_900);
                cur_paras.push_str(&render_paragraph(
                    spans,
                    1900,
                    false,
                    true,
                    342_900,
                    None,
                    "l",
                    muted,
                    accent,
                    &mut hlinks,
                ));
            }
            SlideBlock::CodeBlock { lang, code } => {
                flush_text(&mut items, &mut cur_paras, &mut cur_text_h);
                let lang_lines = if lang.is_empty() { 0 } else { 1 };
                let code_lines = code.lines().count().max(1) as i64;
                let line_h = 257_175; // ~15pt * 1.35 in EMU
                let insets = 2 * 137_160 + if lang_lines > 0 { 100_000 } else { 0 };
                let est_h = ((lang_lines + code_lines) * line_h + insets).min(CONTENT_H_EMU);
                items.push(LayoutItem::CodeBox {
                    lang: lang.as_str(),
                    code: code.as_str(),
                    est_h,
                });
            }
        }
    }
    flush_text(&mut items, &mut cur_paras, &mut cur_text_h);

    let mut shapes_xml = String::new();
    let mut shape_id = 2;

    if items.len() == 1 {
        if let LayoutItem::TextGroup { paragraphs, .. } = &items[0] {
            shapes_xml.push_str(&format!(
                r#"<p:sp>
  <p:nvSpPr>
    <p:cNvPr id="{shape_id}" name="Content"/>
    <p:cNvSpPr txBox="1"/>
    <p:nvPr/>
  </p:nvSpPr>
  <p:spPr>
    <a:xfrm>
      <a:off x="{MARGIN_X_EMU}" y="{MARGIN_Y_EMU}"/>
      <a:ext cx="{CONTENT_W_EMU}" cy="{CONTENT_H_EMU}"/>
    </a:xfrm>
    <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
    <a:noFill/>
  </p:spPr>
  <p:txBody>
    <a:bodyPr wrap="square" anchor="{anchor}" lIns="0" tIns="0" rIns="0" bIns="0"/>
    <a:lstStyle/>
    {paragraphs}
  </p:txBody>
</p:sp>"#,
                anchor = pptx_valign(valign),
            ));
        }
    }

    if shapes_xml.is_empty() && !items.is_empty() {
        let total_h: i64 = items
            .iter()
            .map(|it| match it {
                LayoutItem::TextGroup { est_h, .. } | LayoutItem::CodeBox { est_h, .. } => *est_h,
            })
            .sum::<i64>()
            + CODE_GAP_EMU * (items.len().saturating_sub(1) as i64);

        let mut y = match valign {
            VerticalAlign::Top => MARGIN_Y_EMU,
            VerticalAlign::Center => MARGIN_Y_EMU + (CONTENT_H_EMU - total_h).max(0) / 2,
            VerticalAlign::Bottom => MARGIN_Y_EMU + (CONTENT_H_EMU - total_h).max(0),
        };

        let mut code_idx = 0;
        for item in &items {
            match item {
                LayoutItem::TextGroup { paragraphs, est_h } => {
                    shapes_xml.push_str(&format!(
                        r#"<p:sp>
  <p:nvSpPr>
    <p:cNvPr id="{shape_id}" name="Content"/>
    <p:cNvSpPr txBox="1"/>
    <p:nvPr/>
  </p:nvSpPr>
  <p:spPr>
    <a:xfrm>
      <a:off x="{MARGIN_X_EMU}" y="{y}"/>
      <a:ext cx="{CONTENT_W_EMU}" cy="{est_h}"/>
    </a:xfrm>
    <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
    <a:noFill/>
  </p:spPr>
  <p:txBody>
    <a:bodyPr wrap="square" anchor="t" lIns="0" tIns="0" rIns="0" bIns="0"/>
    <a:lstStyle/>
    {paragraphs}
  </p:txBody>
</p:sp>"#,
                    ));
                    shape_id += 1;
                    y += *est_h + CODE_GAP_EMU;
                }
                LayoutItem::CodeBox { lang, code, est_h } => {
                    code_idx += 1;
                    let mut code_paras = String::new();
                    if !lang.is_empty() {
                        code_paras.push_str(&format!(
                            r#"<a:p><a:pPr algn="l"><a:spcAft><a:spcPts val="600"/></a:spcAft></a:pPr><a:r><a:rPr lang="en-US" sz="1200" b="1"><a:solidFill><a:srgbClr val="{muted_hex}"/></a:solidFill><a:latin typeface="Menlo"/></a:rPr><a:t>{lang}</a:t></a:r></a:p>"#,
                            muted_hex = hex_rgb(muted),
                            lang = escape_xml(lang),
                        ));
                    }
                    for line in code.lines() {
                        let text = if line.is_empty() { " " } else { line };
                        code_paras.push_str(&format!(
                            r#"<a:p><a:pPr algn="l"/><a:r><a:rPr lang="en-US" sz="1500"><a:solidFill><a:srgbClr val="{fg_hex}"/></a:solidFill><a:latin typeface="Menlo"/></a:rPr><a:t>{text}</a:t></a:r></a:p>"#,
                            fg_hex = hex_rgb(fg),
                            text = escape_xml(text),
                        ));
                    }
                    if code_paras.is_empty() {
                        code_paras.push_str(r#"<a:p><a:endParaRPr lang="en-US"/></a:p>"#);
                    }
                    shapes_xml.push_str(&format!(
                        r#"<p:sp>
  <p:nvSpPr>
    <p:cNvPr id="{shape_id}" name="CodeBlock {code_idx}"/>
    <p:cNvSpPr/>
    <p:nvPr/>
  </p:nvSpPr>
  <p:spPr>
    <a:xfrm>
      <a:off x="{MARGIN_X_EMU}" y="{y}"/>
      <a:ext cx="{CONTENT_W_EMU}" cy="{est_h}"/>
    </a:xfrm>
    <a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 3000"/></a:avLst></a:prstGeom>
    <a:solidFill><a:srgbClr val="{code_bg_hex}"/></a:solidFill>
    <a:ln w="12700"><a:solidFill><a:srgbClr val="{muted_hex}"/></a:solidFill></a:ln>
  </p:spPr>
  <p:txBody>
    <a:bodyPr wrap="square" anchor="t" lIns="182880" tIns="137160" rIns="182880" bIns="137160"/>
    <a:lstStyle/>
    {code_paras}
  </p:txBody>
</p:sp>"#,
                        code_bg_hex = hex_rgb(code_bg),
                        muted_hex = hex_rgb(muted),
                    ));
                    shape_id += 1;
                    y += *est_h + CODE_GAP_EMU;
                }
            }
        }
    }

    let slide_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg>
      <p:bgPr>
        <a:solidFill><a:srgbClr val="{bg_hex}"/></a:solidFill>
        <a:effectLst/>
      </p:bgPr>
    </p:bg>
    <p:spTree>
      <p:nvGrpSpPr>
        <p:cNvPr id="1" name=""/>
        <p:cNvGrpSpPr/>
        <p:nvPr/>
      </p:nvGrpSpPr>
      <p:grpSpPr>
        <a:xfrm>
          <a:off x="0" y="0"/>
          <a:ext cx="0" cy="0"/>
          <a:chOff x="0" y="0"/>
          <a:chExt cx="0" cy="0"/>
        </a:xfrm>
      </p:grpSpPr>
      {shapes_xml}
    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sld>"#,
        bg_hex = hex_rgb(bg),
    );

    let mut rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
    );
    for (i, url) in hlinks.iter().enumerate() {
        let rid = i + 2;
        rels.push_str(&format!(
            r#"
  <Relationship Id="rId{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{url}" TargetMode="External"/>"#,
            url = escape_xml(url),
        ));
    }
    rels.push_str("\n</Relationships>");

    (slide_xml, rels)
}

fn estimate_para_height_emu(spans: &[Span], sz_hundredths: u32, mar_l: i64) -> i64 {
    let pt = (sz_hundredths as f64) / 100.0;
    let avail_w_pt = ((CONTENT_W_EMU - mar_l).max(914_400) as f64) / 12_700.0;
    let chars_per_line = (avail_w_pt / (pt * 0.55)).max(12.0);
    let total_chars: usize = spans.iter().map(|s| s.text.chars().count()).sum();
    let explicit_breaks: usize = spans.iter().map(|s| s.text.matches('\n').count()).sum();
    let wrapped_lines = ((total_chars as f64) / chars_per_line).ceil().max(1.0) as i64;
    let lines = wrapped_lines.max(1 + explicit_breaks as i64);
    let line_h_emu = (pt * 1.3 * 12_700.0) as i64;
    let space_after_emu = 10 * 12_700; // 10pt
    lines * line_h_emu + space_after_emu
}

enum BulletKind {
    Unordered,
    Ordered,
}

#[allow(clippy::too_many_arguments)]
fn render_paragraph(
    spans: &[Span],
    base_sz: u32,
    force_bold: bool,
    force_italic: bool,
    mar_l: i64,
    bullet: Option<BulletKind>,
    algn: &str,
    default_color: Color32,
    link_color: Color32,
    hlinks: &mut Vec<String>,
) -> String {
    let bullet_xml = match bullet {
        Some(BulletKind::Unordered) => r#"<a:buChar char="•"/>"#,
        Some(BulletKind::Ordered) => r#"<a:buAutoNum type="arabicPeriod"/>"#,
        None => r#"<a:buNone/>"#,
    };
    let indent_attr = if bullet.is_some() {
        r#" indent="-228600""#
    } else {
        ""
    };

    let mut runs = String::new();
    for span in spans {
        let sz = if span.code {
            (base_sz * 9) / 10
        } else {
            base_sz
        };
        let b = if force_bold || span.bold { r#" b="1""# } else { "" };
        let i = if force_italic || span.italic { r#" i="1""# } else { "" };
        let strike = if span.strike {
            r#" strike="sngStrike""#
        } else {
            ""
        };
        let u = if span.link.is_some() { r#" u="sng""# } else { "" };
        let color = if span.link.is_some() {
            link_color
        } else {
            default_color
        };
        let font = if span.code {
            r#"<a:latin typeface="Menlo"/>"#
        } else {
            r#"<a:latin typeface="Helvetica Neue"/>"#
        };
        let hlink_xml = if let Some(url) = &span.link {
            hlinks.push(url.clone());
            let rid = hlinks.len() + 1;
            format!(r#"<a:hlinkClick r:id="rId{rid}"/>"#)
        } else {
            String::new()
        };

        runs.push_str(&format!(
            r#"<a:r><a:rPr lang="en-US" sz="{sz}"{b}{i}{strike}{u}><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill>{font}{hlink_xml}</a:rPr><a:t>{text}</a:t></a:r>"#,
            hex = hex_rgb(color),
            text = escape_xml(&span.text),
        ));
    }

    format!(
        r#"<a:p><a:pPr algn="{algn}" marL="{mar_l}"{indent_attr}><a:spcAft><a:spcPts val="1000"/></a:spcAft>{bullet_xml}</a:pPr>{runs}<a:endParaRPr lang="en-US"/></a:p>"#
    )
}

fn content_types_xml(slide_count: usize) -> String {
    let mut overrides = String::new();
    for i in 1..=slide_count {
        overrides.push_str(&format!(
            r#"
  <Override PartName="/ppt/slides/slide{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
  <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
  <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>{overrides}
</Types>"#
    )
}

fn presentation_xml(slide_count: usize) -> String {
    let mut sld_ids = String::new();
    for i in 1..=slide_count {
        let id = 255 + i;
        let rid = i + 1;
        sld_ids.push_str(&format!(r#"<p:sldId id="{id}" r:id="rId{rid}"/>"#));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
  <p:sldIdLst>{sld_ids}</p:sldIdLst>
  <p:sldSz cx="{SLIDE_W_EMU}" cy="{SLIDE_H_EMU}" type="screen16x9"/>
  <p:notesSz cx="{SLIDE_H_EMU}" cy="{SLIDE_W_EMU}"/>
</p:presentation>"#
    )
}

fn presentation_rels_xml(slide_count: usize) -> String {
    let mut rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
    );
    for i in 1..=slide_count {
        let rid = i + 1;
        rels.push_str(&format!(
            r#"
  <Relationship Id="rId{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{i}.xml"/>"#
        ));
    }
    let theme_rid = slide_count + 2;
    rels.push_str(&format!(
        r#"
  <Relationship Id="rId{theme_rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>
</Relationships>"#
    ));
    rels
}

const ROOT_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"#;

const SLIDE_MASTER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
    </p:spTree>
  </p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
  <p:txStyles>
    <p:titleStyle><a:lvl1pPr algn="l"><a:defRPr sz="4200"/></a:lvl1pPr></p:titleStyle>
    <p:bodyStyle><a:lvl1pPr algn="l"><a:defRPr sz="2000"/></a:lvl1pPr></p:bodyStyle>
    <p:otherStyle><a:lvl1pPr algn="l"><a:defRPr sz="1800"/></a:lvl1pPr></p:otherStyle>
  </p:txStyles>
</p:sldMaster>"#;

const SLIDE_MASTER_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#;

const SLIDE_LAYOUT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
  <p:cSld name="Blank">
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>"#;

const SLIDE_LAYOUT_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#;

const THEME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Represent">
  <a:themeElements>
    <a:clrScheme name="Represent">
      <a:dk1><a:srgbClr val="1A1A1E"/></a:dk1>
      <a:lt1><a:srgbClr val="EEEEEE"/></a:lt1>
      <a:dk2><a:srgbClr val="424242"/></a:dk2>
      <a:lt2><a:srgbClr val="D3D3D3"/></a:lt2>
      <a:accent1><a:srgbClr val="1565C0"/></a:accent1>
      <a:accent2><a:srgbClr val="64B5F6"/></a:accent2>
      <a:accent3><a:srgbClr val="43A047"/></a:accent3>
      <a:accent4><a:srgbClr val="FB8C00"/></a:accent4>
      <a:accent5><a:srgbClr val="E53935"/></a:accent5>
      <a:accent6><a:srgbClr val="800080"/></a:accent6>
      <a:hlink><a:srgbClr val="1565C0"/></a:hlink>
      <a:folHlink><a:srgbClr val="64B5F6"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="Represent">
      <a:majorFont><a:latin typeface="Helvetica Neue"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Helvetica Neue"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="Represent">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::parse_deck;
    use std::io::Read;
    use zip::ZipArchive;

    fn read_entry(archive: &mut ZipArchive<Cursor<Vec<u8>>>, name: &str) -> String {
        let mut f = archive.by_name(name).expect(name);
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        s
    }

    #[test]
    fn builds_valid_16x9_pptx_archive() {
        let src = "---\nbackground: \"#1e1e2e\"\nalign: center\nvalign: center\n---\n\n# Hello & \"World\"\n\n- **Bold** and *italic* and ~~strike~~\n- [Link](https://example.com)\n\n---\n\n```rust\nfn main() {}\n```\n";
        let deck = parse_deck(src);
        let bytes = build_pptx_bytes(&deck).unwrap();

        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let ct = read_entry(&mut archive, "[Content_Types].xml");
        assert!(ct.contains("/ppt/slides/slide1.xml"));
        assert!(ct.contains("/ppt/slides/slide2.xml"));

        let pres = read_entry(&mut archive, "ppt/presentation.xml");
        assert!(pres.contains(r#"cx="12192000" cy="6858000" type="screen16x9""#));

        let s1 = read_entry(&mut archive, "ppt/slides/slide1.xml");
        assert!(s1.contains(r#"<a:srgbClr val="1E1E2E"/>"#));
        assert!(s1.contains(r#"anchor="ctr""#));
        assert!(s1.contains(r#"algn="ctr""#));
        assert!(s1.contains("Hello "));
        assert!(s1.contains("&amp;"));
        assert!(s1.contains("&quot;World&quot;"));
        assert!(s1.contains(r#"b="1""#));
        assert!(s1.contains(r#"i="1""#));
        assert!(s1.contains(r#"strike="sngStrike""#));
        assert!(s1.contains(r#"<a:hlinkClick r:id="rId2"/>"#));

        let s1_rels = read_entry(&mut archive, "ppt/slides/_rels/slide1.xml.rels");
        assert!(s1_rels.contains("https://example.com"));

        let s2 = read_entry(&mut archive, "ppt/slides/slide2.xml");
        assert!(s2.contains(r#"name="CodeBlock 1""#));
        assert!(s2.contains("fn main() {}"));
    }
}

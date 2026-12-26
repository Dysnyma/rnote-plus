# Local Piet Cairo patch

Source [linebender/piet @ 22210f03](https://github.com/linebender/piet/tree/22210f03b8a2b203e2ad5ba9b600ed17f4a9407a/piet-cairo) under Apache-2.0 OR MIT. Both licenses are included here. This is the same revision pinned by the application for Piet.

The production source is copied from piet-cairo/src. The only runtime change is in lib.rs. CairoRenderContext stores Option<CairoText> and creates it on the first call to text(). Pure shape and ink rendering therefore never initializes a font map. Layout and glyph drawing are unchanged. The standalone manifest expands workspace metadata and omits upstream benchmark and development targets. Keep versions in sync with Piet, or drop this patch when upstream provides the equivalent behavior.

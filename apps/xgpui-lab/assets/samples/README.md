# Embedded lab samples

These files are compiled into the application. No source checkout or external sample folder is needed at runtime. Optional file pickers accept user artwork.

- `fonts/IBMPlexSans-Regular.ttf`, `fonts/IBMPlexSans-SemiBold.ttf`, `fonts/IBMPlexSans-Italic.ttf` and `fonts/IBMPlexSans-SemiBoldItalic.ttf`: IBM Plex, SIL Open Font License; see [license](../../licenses/fonts/IBM-Plex.txt). The weights and italics are copied unchanged from xgpui's `gpui/crates/gpui/assets/fonts/ibm-plex-sans` for the styled Paragraphs samples, since synthetic bold and italic are unsupported.
- `fonts/InterVariable.ttf`: Inter, SIL Open Font License; see [license](../../licenses/fonts/Inter.txt).
- `fonts/NotoSansArabic.ttf` and `fonts/NotoSansHebrew.ttf`: Noto Sans, SIL Open Font License; see [license](../../licenses/fonts/NotoSans.txt).
- `fonts/cozette.otb`: the unmodified OpenType bitmap font from [Cozette v.1.30.0](https://github.com/slavfox/Cozette/releases/tag/v.1.30.0), MIT; see [license](../../licenses/fonts/Cozette.txt). SHA-256 `cbcb83dc626b55eae5d79808a2db2fc87bdc0886b63d0226a5789968f8392d49`.
- `fonts/test_glyphs-glyf_colr_1.ttf`: the unmodified COLRv1 Static Test Glyphs font from [googlefonts/color-fonts](https://github.com/googlefonts/color-fonts/blob/e830e042b0e93fd5b0197a7fe9f0398f6d87f467/fonts/test_glyphs-glyf_colr_1.ttf), Apache-2.0; see [license](../../licenses/fonts/color-fonts.txt). SHA-256 `8aa611b1ca97044ac6f13dc982fde29256612f0a5acc6ef47ca541a7a5b99b28`.

- `fonts/RobotoFlex.ttf`: Roboto Flex, copied unchanged from Google Fonts `ofl/robotoflex` at revision `8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5`, SIL Open Font License; see [license](../../licenses/fonts/RobotoFlex.txt). SHA-256 `9b523f7d82593df0107173849ebb8c817471a1df4b4fb2c3cbf40cfd810c8281`. Its `wght`, `wdth`, `slnt` and `opsz` axes drive the Axes page.

Cozette, the COLRv1 test glyphs and Roboto Flex come from xgpui's `extensions/crates/xgpui-parley/tests/fonts`, which records the same sources and hashes.
- `shader/blue_noise.bin`: unmodified xgpui shader fixture, Apache-2.0; see [NOTICE](../../NOTICE).
- `svg/camera.svg` (AJ_Digital_Camera.svg): AJ Ashton, public domain.
- `svg/grapes.svg` (rg1024_green_grapes.svg) and `svg/metal.svg` (rg1024_metal_effect.svg): rg1024, public domain / CC0-1.0.
- `svg/dragon.svg` (Dragon_clip_art.svg): Ebaychatter0, CC-BY-SA-3.0, unmodified. [Source and attribution](https://commons.wikimedia.org/wiki/File:Dragon_clip_art.svg), [license](https://creativecommons.org/licenses/by-sa/3.0/).

The [SVG manifest](../../src/svg_lab/corpus.json) retains source URLs, attribution, license links and SHA-256 hashes. Files are renamed to short names (camera, grapes, metal, dragon); the artwork itself is unmodified. The corpus runs these four documents at five zoom levels and two raster budgets (40 cases). Artwork with unclear or noncommercial redistribution terms is excluded.

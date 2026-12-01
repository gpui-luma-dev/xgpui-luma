# Custom Control Examples

How an app restyles an SDK control locally, without rewriting it. One page per control family
(Slider Styles is the first); every page is a grid of cards; every card holds one live sample.

## Where things are

```
custom_controls/
  samples/<control>/<sample>/   <- the samples. Start here.
      mod.rs                       the sample's body and its entry point, `sample()`
      template.rs, hue.rs, ...     any custom template or track it needed
  pages/<page>.rs               a page: its title, its text, and the list of samples it shows
  kit/                          the framework (you rarely touch it)
      card.rs                      the card: title, subtitle, sample space, footer, size, activation
      type_scale.rs                the text sizes every sample uses
      backdrop.rs                  the dot grid and oval glow behind the page
      gallery.rs                   lays the cards out and tracks the active one
      sample.rs                    `Sample` and `Rung`, what a sample hands the gallery
  mod.rs                        the destination: its pages, sidebar and name lookup
```

A dev looking for the Range slider opens `samples/slider/range/`. Everything specific to it is in
that folder.

## The card

Every card has the same four parts in the same places: a **title** (the sample's name), a
**subtitle** (the lowest customization rung the sample needed), the **sample space**, and a
**footer**. Only the size changes: `CardSize::STANDARD` is 210 x 258; `CardSize::WIDE` is two
standard cards wide, for controls that need more room. The parts stay where they are.

Text inside a sample uses the sizes in `kit/type_scale.rs` (`card_text`, `sample_header`, and the
constants), so every card reads at the same scale. Colors come from the look (`look.chrome()`,
`look.resolve_step(..)`), so a sample follows light and dark with no extra work.

## Add a sample to an existing page

1. Make `samples/<control>/<name>/mod.rs`. Copy a small sample (`knob/` or `bubble/`) and change it.
   Its entry point is `pub(crate) fn sample(look, index, cx) -> Sample`; set `name`, `rung` and
   `size`. Use `index` in the control's change handler: `this.activate_index(index, cx)`, so a
   control that moves for any reason (the keyboard included) activates its card.
2. Put any custom template or track beside it (`template.rs`) and declare it in `mod.rs`.
3. Add `pub(crate) mod <name>;` to `samples/<control>/mod.rs`.
4. Add `<name>::sample` to the `builds` list in `pages/<page>.rs`.

## Add a control family (progress, button, check, radio, ...)

1. Make `samples/<control>/mod.rs` and a folder per sample, as above. Add `pub(crate) mod <control>;`
   to `samples/mod.rs`.
2. Make `pages/<control>_styles.rs`, copying `pages/slider_styles.rs`: a `PageSpec` with its own
   `id`, `title`, `lede`, `note` and the list of samples. Declare it in `pages/mod.rs`.
3. Add the page's name to `PAGES` in `mod.rs` and build it in `page()` there. The destination only
   builds Slider Styles for now, so a second page also needs a way to pick the page in `page()`
   and in the lab's `app.rs` (it holds one page entity).

Nothing in `kit/` changes for any of this.

## Interaction model

A card is inactive until activated. A press anywhere on it activates it and is not eaten, so the
same press reaches the control. A control must never move without activating its card, whether by
pointer or keyboard. An inactive card dims only through its own surface and border, so a control's
knob stays opaque.

## Try a page

```powershell
cargo run -p xgpui-lab -- --open "Slider Styles" --activate Knob
```

Add `--theme light` or `--theme dark`, and `--capture out.png --size 1600x1100` for a screenshot.

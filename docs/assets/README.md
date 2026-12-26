# noeo assets

The logo, icons and design tokens of noeo. Every file here is generated: a change is made at the source and copied in, never edited in place.

| Use | File |
| --- | --- |
| App icon | `noeo-icon.svg`, or a PNG at 512, 192, 32 or 16 px |
| Icon for platforms that round it themselves (Android, iOS) | `noeo-icon-square.svg`, `noeo-icon-180.png` |
| Browser tab | `noeo-icon-tab.svg` with `noeo-icon-192.png` as the fallback |
| Logo | `noeo-logo-{dark,light}.svg` |
| Logo at small sizes | `noeo-mark-64-*`, `noeo-mark-32-*`, `noeo-mark-16-*` |
| Name | `noeo-wordmark-{dark,light}.svg` |
| One colour (print, a system tray) | `noeo-letter-black.svg`, `noeo-letter-white.svg` |
| Colours, spacing, radius, type | `tokens/tokens.css`, `tokens/tokens.json`; `tokens/theme.css` maps them to Tailwind |

`dark` and `light` name the background a file is made for. `noeo-icon-dark.svg` and `noeo-icon-light.svg` are the same picture as `noeo-icon.svg`: the app icon doesn't change with the theme.

## Rules

- The name is lower case, also at the start of a sentence.
- In the logo and the wordmark only the pupils and the fine lines are coloured; the letters stay in ink.
- `primary` marks buttons, links and focus. The `data-*` colours are for nodes and charts, `status-*` for states; none stands in for another.
- `pupil` is for shapes, not for text: in light mode its contrast is too low.
- Text is set in Instrument Sans, code and data in JetBrains Mono, both under the SIL Open Font License.

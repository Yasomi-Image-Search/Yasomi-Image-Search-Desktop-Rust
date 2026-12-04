Noto Sans is embedded to provide a default sans-serif family even on machines without installed system fonts. The unmodified variable font is from Google Fonts revision `ea38d571f5afd617cab890d5e86377c75ced3e99`, `ofl/notosans/NotoSans[wdth,wght].ttf`.

SHA-256: `bfb7bb691513f12e734dc346c03a03f784912432d7e3fa8e56efcf906fe86b3d`.

Copyright 2022 The Noto Project Authors. See the accompanying `OFL.txt` for SIL Open Font License 1.1. Preserve that license when distributing the application. System fonts remain available for additional script coverage; this font does not guarantee every language or symbol is present.

Slint 1.19.1's documented `fontique_012::set_shared_collection` registers this family before platform/window initialization and sets the generic sans-serif mapping. `--smoke-test --no-system-fonts` disables system-font discovery for actual renderer verification; it does not uninstall or modify host fonts.

The `unstable-fontique-012` feature exposes this version-specific API. Slint is pinned exactly to 1.19.1; review font registration and renderer tests when upgrading that pin.

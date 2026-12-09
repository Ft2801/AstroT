# Built-in ICC profiles

These profiles are Elle Stone's well-behaved V4 ICC profiles
(https://github.com/ellelstone/elles_icc_profiles), byte for byte as Siril embeds them in
`src/core/icc_default_profiles.h`.

| File                         | Colour space            | Tone response |
| ---------------------------- | ----------------------- | ------------- |
| `sRGB_elle_V4_g10.icc`       | sRGB primaries, D65     | linear        |
| `sRGB_elle_V4_srgbtrc.icc`   | sRGB primaries, D65     | sRGB          |
| `Rec2020_elle_V4_g10.icc`    | Rec.2020 primaries, D65 | linear        |
| `Rec2020_elle_V4_rec709.icc` | Rec.2020 primaries, D65 | Rec.709       |
| `Gray_elle_V4_g10.icc`       | gray, D65               | linear        |
| `Gray_elle_V4_srgbtrc.icc`   | gray, D65               | sRGB          |
| `Gray_elle_V4_rec709.icc`    | gray, D65               | Rec.709       |

Copyright 2015 Elle Stone. Licensed under the Creative Commons Attribution-ShareAlike 3.0
Unported License (CC BY-SA 3.0), https://creativecommons.org/licenses/by-sa/3.0/.

`DisplayP3.icc` is the Display P3 profile of Seti Astro Suite Pro
(`src/setiastro/saspro/legacy/resources/DisplayP3.icc`, GPL-3.0), byte for byte: the working colour
space of its Soft Proof, which `soft_proof` follows.

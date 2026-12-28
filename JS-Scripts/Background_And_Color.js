// -----------------------------------------------------------------------------
// This file is part of AstroT, a Professional Astrophotography Processing Suite.
// Copyright (C) 2026 Fabio Tempera (Ft2801)
//
// AstroT is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.
//
// AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
// A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with
// AstroT.  If not, see <https://www.gnu.org/licenses/>.
//
// -----------------------------------------------------------------------------
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

// =============================================================================
// Background_And_Color.js
//
// Typical linear-stage cleanup of a colour image: gradient removal,
// background neutralization and green noise removal, then a stretch to
// check the result.
// =============================================================================

var view = App.activeWindow();
if (!view) {
  Console.error("Open an image first.");
} else if (view.image.channels !== 3) {
  Console.warn("This workflow is meant for colour images.");
} else {
  var img = view.image;

  // 1. Automatic background extraction: degree 2 polynomial, 20 samples per row.
  var abe = new ABE();
  abe.degree = 2;
  abe.samples = 20;
  Console.log(abe.executeOn(view));

  // 2. Neutralize the background on a corner region (no stars expected there).
  var bn = new BackgroundNeutralization();
  bn.left = 0;
  bn.top = 0;
  bn.width = Math.max(16, Math.floor(img.width / 8));
  bn.height = Math.max(16, Math.floor(img.height / 8));
  bn.executeOn(view);

  // 3. SCNR: average neutral protection, full strength.
  var scnr = new SCNR();
  scnr.method = 0;
  scnr.amount = 1.0;
  scnr.executeOn(view);

  // 4. Stretch to inspect the result.
  new Stretch().executeOn(view);

  var st = img.getStatistics();
  Console.log(
    "Median R/G/B: " +
      st.median
        .map(function (m) {
          return m.toFixed(4);
        })
        .join(" / ")
  );
}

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
// Auto_Stretch_Workflow.js
//
// Linear to display in three steps: statistical stretch, a gentle contrast
// curve and a saturation boost. Each step is one entry of the history.
// =============================================================================

var view = App.activeWindow();
if (!view) {
  Console.error("Open an image first.");
} else {
  var img = view.image;
  Console.log(
    "Image: " + view.title + " (" + img.width + "x" + img.height + ", " + img.channels + " ch)"
  );
  Console.log(
    "Medians before: " +
      img
        .medians()
        .map(function (m) {
          return m.toFixed(5);
        })
        .join(", ")
  );

  // 1. Statistical stretch: the median goes to the target, black point at 5 sigma.
  var s = new Stretch();
  s.targetMedian = 0.22;
  s.linked = img.channels === 1; // unlinked removes a colour cast on RGB
  s.executeOn(view);

  // 2. Soft S curve for contrast.
  var c = new Curves();
  c.points = [
    [0, 0],
    [0.25, 0.22],
    [0.75, 0.8],
    [1, 1],
  ];
  c.executeOn(view);

  // 3. Saturation, colour images only.
  if (img.channels === 3) {
    var sat = new Saturation();
    sat.amount = 1.3;
    sat.executeOn(view);
  }

  Console.log(
    "Medians after: " +
      img
        .medians()
        .map(function (m) {
          return m.toFixed(4);
        })
        .join(", ")
  );
  Console.log("Done: use Undo to step back through the three steps.");
}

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
// Image_Report.js
//
// Prints size, header keywords, per-channel statistics and the histogram
// peak of every open image. Read-only: nothing is modified.
// =============================================================================

var views = App.windows();
if (views.length === 0) {
  Console.error("No image open.");
}

var names = ["R", "G", "B"];
var keys = ["OBJECT", "EXPTIME", "FILTER", "INSTRUME", "GAIN", "CCD-TEMP"];

for (var v = 0; v < views.length; v++) {
  var view = views[v];
  var img = view.image;
  Console.info(
    view.title + "  " + img.width + "x" + img.height + "  " + img.channels + " channel(s)"
  );
  if (view.filePath) {
    Console.log("  File: " + view.filePath);
  }

  // FITS keywords that are present.
  for (var k = 0; k < keys.length; k++) {
    var val = img.getHeaderValue(keys[k]);
    if (val !== undefined && val !== null && String(val).length > 0) {
      Console.log("  " + keys[k] + " = " + val);
    }
  }

  // Statistics: one value per channel in each array.
  var st = img.getStatistics();
  for (var c = 0; c < img.channels; c++) {
    var label = img.channels === 1 ? "L" : names[c];
    Console.log(
      "  " +
        label +
        ": min " +
        st.min[c].toFixed(5) +
        "  median " +
        st.median[c].toFixed(5) +
        "  mean " +
        st.mean[c].toFixed(5) +
        "  max " +
        st.max[c].toFixed(5)
    );
  }

  // Histogram peak (the background level on most deep-sky images).
  var bins = 1024;
  var hist = img.computeHistogram(bins);
  for (var h = 0; h < hist.length; h++) {
    var peak = 0;
    for (var i = 1; i < bins; i++) {
      if (hist[h][i] > hist[h][peak]) {
        peak = i;
      }
    }
    Console.log(
      "  Peak " + (img.channels === 1 ? "L" : names[h]) + ": " + (peak / (bins - 1)).toFixed(4)
    );
  }
}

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
// Narrowband_Combine.js
//
// Finds the open Ha, OIII and SII images by their titles and combines
// them into a SHO colour image (Ha+OIII only: HOO). Then stretches it.
// =============================================================================

function find(tag) {
  var views = App.windows();
  for (var i = 0; i < views.length; i++) {
    if (views[i].title.toUpperCase().indexOf(tag) >= 0) {
      return views[i];
    }
  }
  return null;
}

var ha = find("HA");
var oiii = find("OIII") || find("O3");
var sii = find("SII") || find("S2");

if (!ha || !oiii) {
  Console.error("Open at least an Ha and an OIII image (their titles must contain HA and OIII).");
} else {
  // ChannelCombination takes the image names; the result opens as a new window.
  var cc = new ChannelCombination();
  if (sii) {
    cc.red = sii.title;
    cc.green = ha.title;
    cc.blue = oiii.title; // SHO
    Console.log("Combining SHO: " + sii.title + ", " + ha.title + ", " + oiii.title);
  } else {
    cc.red = ha.title;
    cc.green = oiii.title;
    cc.blue = oiii.title; // HOO
    Console.log("Combining HOO: " + ha.title + ", " + oiii.title);
  }
  cc.executeOn(ha);

  // The combined image is now the active window.
  var rgb = App.activeWindow();
  var s = new Stretch();
  s.linked = false;
  s.executeOn(rgb);
  Console.log("Result: " + rgb.title);
}

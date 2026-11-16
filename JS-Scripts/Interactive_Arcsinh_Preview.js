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

// =============================================================================
// Interactive_Arcsinh_Preview.js
//
// A small dialog: the slider previews an arcsinh stretch on the image
// display (no data changed), Apply runs the real process.
// =============================================================================

var view = App.activeWindow();
if (!view) {
    Console.error("Open an image first.");
} else {
    var LUT_SIZE = 4096;

    // Arcsinh curve with black point: y = asinh(b * x') / asinh(b), x' = (x - bp) / (1 - bp).
    function curve(beta, bp) {
        var lut = [];
        var norm = beta > 0 ? Math.asinh(beta) : 1;
        for (var i = 0; i < LUT_SIZE; i++) {
            var x = Math.max(0, (i / (LUT_SIZE - 1) - bp) / (1 - bp));
            lut.push(beta > 0 ? Math.min(1, Math.asinh(beta * x) / norm) : x);
        }
        return lut;
    }

    function preview() {
        var lut = curve(stretch.value, black.value / 1000);
        view.setPreviewLUT([lut, lut, lut]);
        info.text = "Stretch " + stretch.value + ", black point " + (black.value / 1000).toFixed(3);
    }

    var dlg = new Dialog();
    dlg.windowTitle = "Arcsinh Preview";
    dlg.width = 360;

    var stretch = new Slider();
    stretch.min = 1; stretch.max = 500; stretch.value = 50;
    var black = new Slider();
    black.min = 0; black.max = 100; black.value = 0;   // thousandths
    var info = new Label("");

    stretch.onValueChanged = preview;
    black.onValueChanged = preview;

    var apply = new PushButton("Apply");
    apply.onClick = function () { dlg.ok(); };
    var cancel = new PushButton("Cancel");
    cancel.onClick = function () { dlg.cancel(); };

    var buttons = new HorizontalSizer();
    buttons.addStretch();
    buttons.add(cancel);
    buttons.add(apply);

    var layout = new VerticalSizer();
    layout.add(new Label("Stretch factor"));
    layout.add(stretch);
    layout.add(new Label("Black point (x 0.001)"));
    layout.add(black);
    layout.add(info);
    layout.addSpacing(8);
    layout.add(buttons);
    dlg.setSizer(layout);

    preview();
    var ok = dlg.execute() === 1;
    view.clearPreviewLUT();

    if (ok) {
        var a = new ArcsinhStretch();
        a.stretchFactor = stretch.value;
        a.blackPoint = black.value / 1000;
        a.executeOn(view);
        Console.log("Arcsinh stretch applied (factor " + stretch.value + ").");
    } else {
        Console.log("Cancelled: the image is unchanged.");
    }
}

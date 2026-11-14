// =============================================================================
// Process_Copy_And_Save.js
//
// Works on a copy of the active image without touching the window: the
// copy is stretched, sharpened with wavelets and saved next to the
// original as a 16-bit TIFF.
// =============================================================================

var view = App.activeWindow();
if (!view) {
    Console.error("Open an image first.");
} else if (!view.filePath) {
    Console.error("Save the image to a file first: the copy is written next to it.");
} else {
    // A standalone copy: processes run on it, the window stays as it is.
    var copy = view.image.clone();

    new Stretch().executeOn(copy);

    // Any tool works on the copy too, with the parameters of its window.
    var wav = new Tool("wavelets");
    Console.log("wavelets parameters: " + Object.keys(wav.parameters()).join(", "));
    wav.executeOn(copy);

    var out = view.filePath.replace(/\.[^.\\/]+$/, "") + "_web.tif";
    copy.save(out, "tiff", 1);   // bits: 0=8, 1=16, 2=32 int, 3=32 float
    Console.log("Saved " + out);

    // Open the result in a window of its own.
    App.open(out);
}

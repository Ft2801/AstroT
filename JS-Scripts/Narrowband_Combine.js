// =============================================================================
// Narrowband_Combine.js
//
// Finds the open Ha, OIII and SII images by their titles and combines
// them into a SHO colour image (Ha+OIII only: HOO). Then stretches it.
// =============================================================================

function find(tag) {
    var views = App.windows();
    for (var i = 0; i < views.length; i++) {
        if (views[i].title.toUpperCase().indexOf(tag) >= 0) { return views[i]; }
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
        cc.red = sii.title; cc.green = ha.title; cc.blue = oiii.title;     // SHO
        Console.log("Combining SHO: " + sii.title + ", " + ha.title + ", " + oiii.title);
    } else {
        cc.red = ha.title; cc.green = oiii.title; cc.blue = oiii.title;    // HOO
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

// =============================================================================
// Tools_Explorer.js
//
// Lists every tool with its parameters (key, type, range, default), the
// menu entries scripts can invoke, and shows how to call a tool.
// Edit FILTER to narrow the list.
// =============================================================================

var FILTER = "stretch";   // "" lists everything

var names = Tools.list();
var shown = 0;
for (var i = 0; i < names.length; i++) {
    var info = Tools.info(names[i]);
    var text = (info.name + " " + info.summary).toLowerCase();
    if (FILTER && text.indexOf(FILTER.toLowerCase()) < 0) { continue; }
    shown++;
    Console.info(info.name + ": " + info.summary);
    var params = info.params;
    for (var p = 0; p < params.length; p++) {
        var q = params[p];
        var range = q.options ? q.options.map(function (o) { return o.value; }).join(" | ")
                  : (q.min !== undefined ? q.min + " .. " + q.max : "");
        Console.log("  " + q.key + " (" + q.type + ")  " + range + "  default " + JSON.stringify(q.default));
    }
}
Console.log(shown + " of " + names.length + " tools listed.");

// Menu entries: App.menu(path) acts like a click on them.
var menus = App.menus();
Console.log(menus.length + " menu entries, e.g. " + menus.slice(0, 3).join(", "));

// Calling a tool: new Tool(name) has the defaults of its window.
//   var t = new Tool("asinh");
//   t.beta = 30;
//   t.executeOn(App.activeWindow());
// or in one line:
//   Tools.run("asinh", { beta: 30 }, App.activeWindow());

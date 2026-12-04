(function () {
  try {
    var saved = localStorage.getItem("portdock-theme");
    var dark =
      saved === "dark" ||
      (saved !== "light" &&
        window.matchMedia &&
        window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.setAttribute("data-theme", dark ? "dark" : "light");

    var savedLang = localStorage.getItem("portdock-lang");
    if (savedLang === "en" || savedLang === "vi") {
      document.documentElement.setAttribute("lang", savedLang);
    }
  } catch (_) {}
})();

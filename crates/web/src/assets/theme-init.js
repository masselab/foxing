(function () {
  try {
    var theme = localStorage.getItem("calibre-theme") || "dark";
    if (theme !== "dark") {
      document.documentElement.setAttribute("data-theme", theme);
    }
  } catch (error) {
    document.documentElement.removeAttribute("data-theme");
  }
})();

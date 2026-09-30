(function () {
  try {
    var theme = localStorage.getItem("foxing-theme") || "dark";
    if (theme !== "dark") {
      document.documentElement.setAttribute("data-theme", theme);
    }
  } catch (error) {
    document.documentElement.removeAttribute("data-theme");
  }
})();

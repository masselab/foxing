import { createServer } from "node:http";

const pixel = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
  "base64",
);
const longWord = "Unterwasserforschungsexpeditionsberichtsammlungsherausgabe";
const search = {
  docs: [
    {
      key: "/works/OL1W",
      title: `Vingt mille lieues sous les mers ${longWord}`,
      author_name: ["Jules Verne"],
      first_publish_year: 1870,
      editions: { docs: [{ publisher: [longWord], isbn: ["9782253006329"], language: ["fre"], publish_date: ["2001"], cover_i: 1 }] },
    },
    { key: "/works/OL2W", title: "Twenty Thousand Leagues Under the Sea", author_name: ["Jules Verne"], first_publish_year: 1872 },
  ],
};

const reply = (response, status, type, body) => {
  response.writeHead(status, { "content-type": type });
  response.end(body);
};

const server = createServer((request, response) => {
  const url = new URL(request.url, "http://stand-in");
  if (url.pathname === "/search.json") return reply(response, 200, "application/json", JSON.stringify(search));
  if (url.pathname.startsWith("/works/")) {
    return reply(response, 200, "application/json", JSON.stringify({ description: `Le capitaine Nemo ${longWord} et le Nautilus.` }));
  }
  if (url.pathname.startsWith("/b/id/")) return reply(response, 200, "image/png", pixel);
  if (url.pathname === "/books/v1/volumes") return reply(response, 503, "application/json", "{}");
  return reply(response, 404, "text/plain", "");
});

server.listen(Number(process.argv[2]), "127.0.0.1");

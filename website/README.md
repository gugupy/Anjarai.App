# anjarai.app

The marketing site for Anjarai. Plain HTML, CSS and JavaScript; no build step.

- `index.html`: the page
- `styles.css`: all styles (palette and type scale at the top)
- `main.js`: the working app mock, the expanding lists (linked to the spice box and feature panels), and small interactions
- `assets/`: icons, copied here by `assets/icon/build.sh`

Preview by opening `index.html` in a browser, or serve the folder:

```sh
python3 -m http.server -d website 8000
```

Deploy the folder as-is to any static host (GitHub Pages, Cloudflare Pages, Netlify).
Fonts load from Google Fonts (Newsreader, IBM Plex Mono).

# TinyWorld website

The static site serves Vietnamese at `/` and English at `/en/`. It uses plain HTML, CSS and JavaScript.
The checked-in pages are ready to serve.

The miniature desktop at the top uses the app's actual pets. Click, drag, drop or throw a pet,
double-click to see the time, or move and close windows. Below it are a demo with files, a weather
demo, a fishing section, a character gallery and a download button that checks GitHub Releases when the page loads.

## Files

| Path                                                       | Purpose                                                                                                | Edit directly? |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ | -------------- |
| `i18n/vi.json`, `i18n/en.json`                             | Website copy. Keep the keys identical in both languages.                                               | Yes            |
| `i18n/page.html`                                           | Shared template with `{{t.key}}` placeholders                                                          | Yes            |
| `style.css`, `js/*.js` such as `js/desk.js`, `js/files.js` | Layout, styling and interactions                                                                       | Yes            |
| `src/weather.ts`                                           | TypeScript version of `crates/overlay/src/weather.rs` for the demo. Keep both implementations in sync. | Yes            |
| `_headers`                                                 | Cloudflare HTTP headers, including image caching                                                       | Yes            |
| `index.html`, `en/index.html`                              | Generated localized pages                                                                              | No             |
| `pets/`, `img/`, `favicon.ico`, `js/gen/`                  | Generated sprites, images and shared modules for weather, dialogue and the lunar calendar              | No             |

The site reads character names, personalities and dialogue from the app's translations in
`packages/core/src/i18n/`. The demo with files also takes the pictures on its boxes from
`crates/overlay/src/file_scene/icons.rs`.

## Edit and preview

1. Update both `i18n/vi.json` and `i18n/en.json` for copy changes. Edit `i18n/page.html` for layout changes.
2. Regenerate the site from the repository root. Repeat after changing sprites, app translations,
   `src/weather.ts`, the app's `lines.ts`, CSS or JavaScript.

   ```bash
   pnpm prepare:website
   ```

3. Serve `website/` as the root of a static server. Opening `index.html` over `file://` prevents
   modules and `fetch` from working in the browser. For example, run the local Pages server.

   ```bash
   npx wrangler pages dev website
   ```

The generator uses `https://wangnguen.shop` for canonical links, `og:url` and social preview
images. To change the domain, set `SITE_URL` when generating the pages.

```bash
SITE_URL=https://example.org pnpm prepare:website
```

The app's Build workflow skips pushes that only change `website/`, so website edits alone do not
rebuild the Windows executable.

## Deployment

Every push to `main` that changes `website/` is uploaded to Cloudflare Pages by the
[Deploy website](../.github/workflows/deploy-website.yml) workflow and goes live at https://wangnguen.shop.
To deploy without a change, use **Actions > Deploy website > Run workflow**.

The workflow needs the repository secret `CLOUDFLARE_API_TOKEN` (permission **Account > Cloudflare Pages >
Edit**) and the repository variable `CLOUDFLARE_ACCOUNT_ID`.

## Caching after deployment

HTML stays uncached. The rules in `_headers` allow browsers to cache CSS, JavaScript and images.
Cloudflare also caches CSS and JavaScript for several hours.

To keep returning visitors from loading stale files with new HTML, the generator appends
`?v=<content-hash>` to stylesheet, module, image and data URLs. An import map in `<head>` versions
JavaScript modules that import each other through relative paths. The generator versions `pets.json`
and stores each pet's image version in its `v` field. It also versions fishing artwork, the logo
and the favicon.

Only changed files get new URLs. **Run `pnpm prepare:website` before deployment after editing
`style.css` or `js/`**, even if the page text stays the same.

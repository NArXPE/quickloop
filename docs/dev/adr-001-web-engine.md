# ADR-001 — Motor de documentos web (F3)

**Fecha:** 2026-12-24 · **Estado:** aceptado (decisión del spike F3; el usuario pidió avanzar sin
preguntas por fase).

## Contexto

Quickloop hereda de qlite un renderizador HTML nativo sin scripts (el mismo que dibuja los cuerpos
de correo: `src/documents/mail/html.rs`) y un renderizador Markdown con `pulldown-cmark`. F3 pide
HTML, MHTML, CHM y Markdown extendido (TOC, frontmatter, tablas, Mermaid, AsciiDoc, rst, MDX) con
un spike acotado entre dos motores:

- **A — WebView2 aislado:** proceso WebView2 fuera del AppContainer de cero capacidades, sin acceso
  a archivos ni red, solo HTML generado por Quickloop, CSP estricta, sin DevTools ni navegación.
- **B — Solo nativo Rust:** renderizador HTML propio + `pulldown-cmark`, sin proceso extra.

## Datos considerados

| Criterio | A: WebView2 | B: nativo |
|---|---|---|
| RAM en reposo / por preview | Runtime WebView2: >100 MB de pico por proceso (no cabe en el guard de 12 MB del corpus ligero; se informaría aparte) | Sin proceso extra; el flujo HTML pesa lo mismo que un correo HTML |
| Arranque | Decenas–cientos de ms (crear entorno + proceso) | Mismo orden que el preview actual (~40 ms) |
| Encaje con el sandbox | No entra en el AppContainer de cero capacidades de qlite: exige un helper aparte y revisar el aislamiento | Corre dentro del Viewer y del AppContainer existentes |
| Superficie de ataque | Chromium completo + IPC + CSP que auditar | Parser HTML propio, sin JS, sin red, sin CSS layout |
| Fidelidad | Alta (CSS/JS) | Aproximada: texto, encabezados, listas, tablas, enlaces y colores básicos |
| Coste | +DLL/runtime, proceso aparte y mantenimiento | Módulo Rust pequeño, reutiliza el renderizador de correo |

## Decisión

**B — solo nativo Rust.** Se reutiliza `mail::html::blocks` para HTML/MHTML/.url/CHM y se amplía
`markdown.rs` con frontmatter, MDX, AsciiDoc y reStructuredText básicos. `.svgz` se descomprime
gzip y se dibuja con `resvg` (ya presente). CHM muestra su ficha y el HTML no comprimido que
contenga; las páginas LZX comprimidas de CHM no se descomprimen en esta fase (limitación
documentada). No se añade WebView2, ni proceso auxiliar, ni dependencias nuevas.

## Consecuencias

- HTML con CSS/JS complejos se ve aproximado (como un correo HTML); los scripts nunca se ejecutan
  y no hay peticiones de red.
- El presupuesto de memoria del corpus ligero no cambia; las vistas web se miden con el script
  `dist/bench-baseline.ps1` en el corpus.
- Si en el futuro se quiere fidelidad total, hará falta un helper WebView2 aislado y aprobar un
  presupuesto de RAM aparte (plan F3, opción A).

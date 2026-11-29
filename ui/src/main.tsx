import { StrictMode, lazy, Suspense } from "react";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { ToastProvider } from "./components/Overlays";
import { App } from "./app/App";

// Galerie des primitives : développement uniquement (?galerie), jamais incluse dans un build.
const Gallery = import.meta.env.DEV ? lazy(() => import("./gallery/Gallery").then((m) => ({ default: m.Gallery }))) : null;
const showGallery = Gallery !== null && new URLSearchParams(location.search).has("galerie");

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ToastProvider>
      {showGallery && Gallery ? (
        <Suspense fallback={null}>
          <Gallery />
        </Suspense>
      ) : (
        <App />
      )}
    </ToastProvider>
  </StrictMode>,
);

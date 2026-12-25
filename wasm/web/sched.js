// Pauses the running WebAssembly stack until the next turn of the page's event loop.
export const suspend = new WebAssembly.Suspending(() => new Promise((resolve) => setTimeout(resolve, 0)));

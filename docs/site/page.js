// Drag the window by its title bar: whoever sits on it rides along.
const pane = document.querySelector(".stage .win");
const bar = pane?.querySelector(".bar");
if (bar) {
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let from = null;
  const clamp = (value, most) => Math.max(-most, Math.min(most, value));
  bar.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    from = { x: event.clientX, y: event.clientY };
    bar.setPointerCapture(event.pointerId);
    pane.style.transition = "none";
  });
  bar.addEventListener("pointermove", (event) => {
    if (!from) return;
    const x = clamp(event.clientX - from.x, 160);
    const y = clamp(event.clientY - from.y, 90);
    pane.style.transform = `translate(${x}px, ${y}px)`;
  });
  const drop = () => {
    if (!from) return;
    from = null;
    pane.style.transition = calm ? "none" : "transform 0.9s cubic-bezier(0.3, 1.3, 0.5, 1)";
    pane.style.transform = "";
  };
  bar.addEventListener("pointerup", drop);
  bar.addEventListener("pointercancel", drop);
}

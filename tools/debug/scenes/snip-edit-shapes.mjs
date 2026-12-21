/** The box tool's shapes (rectangle, ellipse, polygon) and the hand's Delete.
 * node tools/debug/shoot.mjs tools/debug/scenes/snip-edit-shapes.mjs
 *
 * Driven the way a person drives it -- presses, drags, clicks on the options
 * bar and keys -- and each scene throws when what came of them is not what the
 * page promises.
 */
const START = `
  const check = (ok, message) => { if (!ok) throw new Error(message); };
  // A press made here is not one the browser is tracking
  Element.prototype.setPointerCapture = function () {};
  const frame = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  const press = (el, type, x, y) => el.dispatchEvent(new PointerEvent(type,
    {clientX: x, clientY: y, button: 0, pointerId: 1, bubbles: true, pointerType: "mouse"}));
  const key = (k, extra) => document.dispatchEvent(new KeyboardEvent("keydown", {key: k, bubbles: true, ...extra}));
  // A picture with something in it to frame and to draw over
  const picture = () => new Promise(done => {
    const c = document.createElement("canvas");
    c.width = 1280; c.height = 800;
    const g = c.getContext("2d");
    g.fillStyle = "#20242c"; g.fillRect(0, 0, 1280, 800);
    g.fillStyle = "#2f6fed"; g.fillRect(80, 80, 420, 240);
    const i = new Image();
    i.onload = () => done(i);
    i.src = c.toDataURL("image/png");
  });
  const stage = $("stage");
  const framed = async (x1, y1, x2, y2) => {
    begin(await picture());
    press(stage, "pointerdown", x1, y1);
    press(stage, "pointermove", x2, y2);
    press(stage, "pointerup", x2, y2);
  };
`;

const OPEN = `
  // What the last run chose is remembered; each scene starts from the defaults
  localStorage.removeItem("shikisha.edit");
  begin(await picture());
  TOOL = "edit";
  openTool({x: 0, y: 0}, {x: 1280, y: 800});
  const area = $("e-area");
  // A point of the picture, as a point of the screen
  const on = (x, y) => { const r = area.getBoundingClientRect(); return [r.left + E.view.ox + x * E.view.s, r.top + E.view.oy + y * E.view.s]; };
  const shapeChip = name => [...$("e-opts").querySelectorAll("button.chip")].find(b => b.textContent === T["snip.edit.shape." + name]);
`;

export default {
  page: 'snip',
  scenes: {
    // The box tool offers its three shapes, the rectangle first and chosen; an
    // ellipse is dragged like a box and is hit on its curve, not its inside
    'snip-edit-shapes': `(async () => {${START}${OPEN}
      editTool("rect");
      const chips = ["rect", "ellipse", "poly"].map(shapeChip);
      check(chips.every(Boolean), "the box tool does not offer its three shapes");
      check(chips[0].classList.contains("on"), "the rectangle is not the first shape chosen");

      chips[1].click();
      check(E.shape === "ellipse" && shapeChip("ellipse").classList.contains("on"), "choosing a shape did not stick");
      check(JSON.parse(localStorage.getItem("shikisha.edit") || "{}").shape === "ellipse", "the shape is not remembered for the next box");
      press(area, "pointerdown", ...on(100, 100));
      press(area, "pointermove", ...on(200, 180));
      press(area, "pointermove", ...on(300, 250));
      press(area, "pointerup", ...on(300, 250));
      const oval = E.objs[E.objs.length - 1];
      check(oval && oval.type === "ellipse" && oval.rw === 200 && oval.rh === 150, "the ellipse was not drawn from the drag");
      // Centre (200,175), radii 100 and 75: the curve is hit, the middle is not
      check(editUnder({x: 300, y: 175}, false) === oval, "a press on the curve of the ellipse does not pick it up");
      check(editUnder({x: 200, y: 175}, false) !== oval, "the inside of the ellipse is picked up like its outline");

      // The polygon is made by presses: corners in turn, the first one closes it
      chips[2].click();
      check(E.shape === "poly", "the polygon shape is not chosen");
      press(area, "pointerdown", ...on(500, 100));
      press(area, "pointerdown", ...on(700, 100));
      press(area, "pointerdown", ...on(700, 300));
      check(E.draft && E.draft.type === "poly" && E.draft.pts.length === 3, "three corners were not kept while drawing");
      check(E.objs.every(o => o.type !== "poly"), "a polygon was made before it was closed");
      // Near the first corner, the pointer snaps to it and says it will close
      press(area, "pointermove", ...on(503, 102));
      check(E.draft.cur.close === true && E.draft.cur.x === 500 && E.draft.cur.y === 100, "the pointer does not snap to the first corner");
      press(area, "pointerdown", ...on(503, 102));
      const closed = E.objs[E.objs.length - 1];
      check(closed && closed.type === "poly" && closed.pts.length === 3 && !E.draft, "a press on the first corner did not close the polygon");
      // Lifting the finger after each press is not the end of a polygon
      press(area, "pointerup", ...on(503, 102));
      check(!E.draft && E.objs.length === 2, "lifting the finger changed the polygon being drawn");

      // A polygon's last side runs back to its first corner, so that side is hit too
      // The triangle's corners are (500,100), (700,100), (700,300): its closing
      // side is the diagonal from (700,300) back to (500,100), through (600,200)
      // Well inside, further from every side than a press can be off by
      check(editUnder({x: 640, y: 150}, false) === null, "the inside of a polygon is picked up");
      check(editUnder({x: 600, y: 200}, false) === closed, "the side back to the first corner is not hit");

      // Enter closes a polygon that has its corners; with two it says why
      press(area, "pointerdown", ...on(100, 500));
      press(area, "pointerdown", ...on(300, 500));
      key("Enter");
      check(E.draft && E.draft.pts.length === 2 && $("e-say").textContent === T["snip.edit.poly.few"], "two corners were closed, or nothing was said");
      press(area, "pointerdown", ...on(200, 650));
      key("Enter");
      const byEnter = E.objs[E.objs.length - 1];
      check(byEnter.type === "poly" && byEnter.pts.length === 3 && !E.draft, "Enter did not close a polygon of three corners");

      // Escape drops a polygon not yet closed, and changes nothing
      press(area, "pointerdown", ...on(900, 500));
      press(area, "pointerdown", ...on(1000, 500));
      const before = E.objs.length;
      key("Escape");
      check(!E.draft && E.objs.length === before, "Escape did not drop the polygon in progress");

      // Choosing another tool drops it too
      press(area, "pointerdown", ...on(900, 600));
      editTool("arrow");
      check(!E.draft, "changing the tool kept a polygon in progress");

      // The shapes are all still drawn, one above the other, and undo takes the last back
      await frame();
      check(E.committed.width === 1280, "the picture lost its size while drawing shapes");
      key("z", {ctrlKey: true});
      check(E.objs.length === before - 1 && !E.objs.includes(byEnter), "undo did not take the last polygon back");
    })()`,

    // The hand picks something up and puts it down: it stays selected, and
    // Delete or the button takes it out, as one step that undo brings back
    'snip-edit-delete': `(async () => {${START}${OPEN}
      editTool("rect");
      shapeChip("poly").click();
      [[600, 100], [800, 100], [800, 300]].forEach(([x, y]) => press(area, "pointerdown", ...on(x, y)));
      press(area, "pointermove", ...on(602, 100));
      press(area, "pointerdown", ...on(600, 100));
      const tri = E.objs[E.objs.length - 1];
      check(tri && tri.type === "poly", "the polygon for the test was not made");

      key("v");
      const del = $("e-del");
      check(E.tool === "move" && !del.hidden, "the delete button is not offered with the hand");
      check(del.classList.contains("off") && !E.sel, "the delete button is lit with nothing picked up");
      key("Delete");
      check(E.objs.includes(tri), "Delete with nothing picked up removed something");

      // Picked up on its edge and put down: still selected, where it was put
      press(area, "pointerdown", ...on(700, 100));
      check(E.sel === tri && !del.classList.contains("off"), "a press on the polygon did not select it");
      press(area, "pointermove", ...on(720, 120));
      press(area, "pointerup", ...on(720, 120));
      const moved = E.objs[E.objs.length - 1];
      check(moved !== tri && moved.type === "poly" && E.sel === moved, "a moved polygon is not still selected");
      check(!E.objs.includes(tri), "the moved polygon kept its old place as well");

      // Delete removes it, as one step
      const steps = E.undo.length;
      key("Delete");
      check(!E.objs.includes(moved) && E.sel === null, "Delete did not remove the selected polygon");
      check(E.undo.length === steps + 1, "Delete is not one step that undo can take back");
      check(del.classList.contains("off"), "the delete button is lit after its thing is gone");
      key("z", {ctrlKey: true});
      check(E.objs.includes(moved), "undo did not bring the deleted polygon back");

      // The button does the same, for what is picked up
      press(area, "pointerdown", ...on(720, 120));
      press(area, "pointerup", ...on(720, 120));
      check(E.sel === moved && !del.classList.contains("off"), "the polygon is not selected for the button");
      del.click();
      check(!E.objs.includes(moved) && E.sel === null, "the button did not remove the selected polygon");

      // A press on nothing takes the selection away, and Delete then does nothing
      key("z", {ctrlKey: true});
      press(area, "pointerdown", ...on(720, 120));
      press(area, "pointerup", ...on(720, 120));
      press(area, "pointerdown", ...on(1200, 750));
      press(area, "pointerup", ...on(1200, 750));
      check(E.sel === null, "a press on nothing kept the selection");
      const left = E.objs.length;
      key("Delete");
      check(E.objs.length === left, "Delete removed something after a press on nothing");

      // Outside the hand, Delete is not the hand's: the button is not offered
      editTool("arrow");
      check($("e-del").hidden, "the delete button is offered with another tool");
      check(!E.sel, "changing the tool kept the selection");
      await frame();
      check(document.documentElement.scrollWidth <= innerWidth, "the editor is wider than the screen");
    })()`,
  },
};

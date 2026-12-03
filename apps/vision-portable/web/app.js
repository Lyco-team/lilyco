"use strict";

const byId = (id) => document.getElementById(id);
const source = byId("source");
const output = byId("output");
const input = byId("file");
const coordinates = ["left", "top", "right", "bottom"].map(byId);
const sourceContext = source.getContext("2d", { willReadFrequently: true });
const outputContext = output.getContext("2d");
let wasm;
let generation = 0;
let loaded = false;
const maxPixels = 4 * 1024 * 1024;

function status(message) {
  byId("status").textContent = message;
}

function resetResult() {
  byId("result").hidden = true;
  byId("save").disabled = true;
}

function readCoordinates() {
  const values = coordinates.map((item) => item.valueAsNumber);
  return values.every((value) => Number.isInteger(value) && value >= -2147483648 && value <= 2147483647)
    ? values : null;
}

function updateSelection() {
  const values = readCoordinates();
  const box = byId("selection");
  box.hidden = true;
  if (!loaded || !values) return;
  const [left, top, right, bottom] = values;
  const clamp = (value, max) => Math.max(0, Math.min(max, value));
  const x1 = clamp(Math.min(left, right), source.width);
  const x2 = clamp(Math.max(left, right), source.width);
  const y1 = clamp(Math.min(top, bottom), source.height);
  const y2 = clamp(Math.max(top, bottom), source.height);
  if (x1 === x2 || y1 === y2) return;
  box.style.left = 100 * x1 / source.width + "%";
  box.style.top = 100 * y1 / source.height + "%";
  box.style.width = 100 * (x2 - x1) / source.width + "%";
  box.style.height = 100 * (y2 - y1) / source.height + "%";
  box.hidden = false;
}

function acceptSource(width, height, paint) {
  if (!width || !height || width * height > maxPixels) {
    status("请选择不超过 419 万像素的图片");
    return;
  }
  const pointer = wasm.image_allocate(width, height);
  if (!pointer) {
    status("无法为这张图片分配内存");
    return;
  }
  source.width = width;
  source.height = height;
  paint(sourceContext);
  const rgba = sourceContext.getImageData(0, 0, width, height).data;
  new Uint8Array(wasm.memory.buffer, pointer, rgba.length).set(rgba);
  loaded = true;
  [0, 0, width, height].forEach((value, index) => { coordinates[index].value = value; });
  byId("image-size").textContent = width + " × " + height + " px";
  byId("stage").hidden = false;
  byId("placeholder").hidden = true;
  byId("crop").disabled = false;
  resetResult();
  updateSelection();
  status("");
}

input.addEventListener("change", () => {
  const file = input.files[0];
  input.value = "";
  if (!file || !wasm) return;
  const latest = ++generation;
  const url = URL.createObjectURL(file);
  const image = new Image();
  image.onload = () => {
    URL.revokeObjectURL(url);
    if (latest === generation) {
      acceptSource(image.naturalWidth, image.naturalHeight, (ctx) => ctx.drawImage(image, 0, 0));
    }
  };
  image.onerror = () => {
    URL.revokeObjectURL(url);
    if (latest === generation) status("无法读取这张图片");
  };
  image.src = url;
});

byId("sample").addEventListener("click", () => {
  if (!wasm) return;
  ++generation;
  acceptSource(96, 64, (ctx) => {
    const image = ctx.createImageData(96, 64);
    for (let y = 0; y < 64; y++) {
      for (let x = 0; x < 96; x++) {
        const offset = (y * 96 + x) * 4;
        image.data.set([x * 2, y * 3, 145, 255], offset);
      }
    }
    ctx.putImageData(image, 0, 0);
  });
});

coordinates.forEach((field) => field.addEventListener("input", () => {
  resetResult();
  updateSelection();
  status("");
}));

byId("controls").addEventListener("submit", (event) => {
  event.preventDefault();
  const values = readCoordinates();
  if (!loaded || !values) {
    status("请输入有效的整数坐标");
    return;
  }
  const pointer = wasm.image_crop(...values);
  if (!pointer) {
    resetResult();
    status("裁剪范围为空");
    return;
  }
  const width = wasm.crop_width();
  const height = wasm.crop_height();
  const data = new Uint8ClampedArray(wasm.memory.buffer, pointer, width * height * 4);
  output.width = width;
  output.height = height;
  outputContext.putImageData(new ImageData(new Uint8ClampedArray(data), width, height), 0, 0);
  byId("output-size").textContent = width + " × " + height + " px";
  byId("result").hidden = false;
  byId("save").disabled = false;
  status("裁剪完成");
});

window.visionSaveResult = (message) => status(message);
byId("save").addEventListener("click", () => {
  const native = globalThis.AndroidVision || globalThis.HarmonyVision;
  if (native && typeof native.save === "function") {
    native.save(output.toDataURL("image/png").split(",", 2)[1]);
    return;
  }
  output.toBlob((blob) => {
    if (!blob) {
      status("无法生成 PNG");
      return;
    }
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.download = "crop.png";
    link.href = url;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 3000);
  }, "image/png");
});

const wasmBytes = Uint8Array.from(atob(byId("wasm").textContent.trim()), (ch) => ch.charCodeAt(0));
WebAssembly.instantiate(wasmBytes).then((module) => {
  wasm = module.instance.exports;
  document.body.dataset.engine = "ready";
}).catch(() => {
  document.body.dataset.engine = "error";
  status("无法初始化裁剪引擎");
});

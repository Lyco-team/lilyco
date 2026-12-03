import { common } from '@kit.AbilityKit';
import { util } from '@kit.ArkTS';
import { fileIo, picker } from '@kit.CoreFileKit';
import { webview } from '@kit.ArkWeb';

class VisionExport {
  private busy: boolean = false;
  private controller: webview.WebviewController;
  private context: common.UIAbilityContext;

  constructor(controller: webview.WebviewController, context: common.UIAbilityContext) {
    this.controller = controller;
    this.context = context;
  }

  save(encoded: string): void {
    if (this.busy || encoded.length > 24 * 1024 * 1024) return;
    this.busy = true;
    this.writePng(encoded).then((saved: boolean) => {
      if (saved) this.message('PNG 已保存');
    }).catch(() => {
      this.message('无法保存 PNG');
    }).finally(() => {
      this.busy = false;
    });
  }

  private async writePng(encoded: string): Promise<boolean> {
    const options = new picker.DocumentSaveOptions();
    options.newFileNames = ['crop.png'];
    const destinations = await new picker.DocumentViewPicker(this.context).save(options);
    if (destinations.length === 0) return false;
    const data = new util.Base64Helper().decodeSync(encoded);
    const file = await fileIo.open(destinations[0], fileIo.OpenMode.WRITE_ONLY | fileIo.OpenMode.TRUNC);
    try {
      await fileIo.write(file.fd, data.buffer);
    } finally {
      await fileIo.close(file);
    }
    return true;
  }

  private message(message: string): void {
    this.controller.runJavaScript('window.visionSaveResult(' + JSON.stringify(message) + ')')
      .catch(() => {});
  }
}

@Entry
@Component
struct Index {
  private controller: webview.WebviewController = new webview.WebviewController();
  private context: common.UIAbilityContext = getContext(this) as common.UIAbilityContext;
  private exporter: VisionExport = new VisionExport(this.controller, this.context);

  private openImage(event: OnShowFileSelectorEvent): boolean {
    const options = new picker.DocumentSelectOptions();
    options.maxSelectNumber = 1;
    options.fileSuffixFilters = ['图片|.png,.jpg,.jpeg,.webp,.gif,.bmp'];
    new picker.DocumentViewPicker(this.context).select(options).then((uris: string[]) => {
      event.result.handleFileList(uris);
    }).catch(() => {
      event.result.handleFileList([]);
    });
    return true;
  }

  build() {
    Column() {
      Web({ src: $rawfile('index.html'), controller: this.controller })
        .javaScriptAccess(true)
        .zoomAccess(false)
        .javaScriptProxy({
          object: this.exporter,
          name: 'HarmonyVision',
          methodList: ['save'],
          controller: this.controller
        })
        .onShowFileSelector((event: OnShowFileSelectorEvent): boolean => this.openImage(event))
        .onLoadIntercept((event: OnLoadInterceptEvent): boolean => {
          const address = event.data.getRequestUrl();
          return address.startsWith('https:') || address.startsWith('http:');
        })
        .width('100%')
        .height('100%')
    }
    .width('100%')
    .height('100%')
  }
}

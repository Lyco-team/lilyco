package org.lilyco.portablevision;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.util.Base64;
import android.webkit.JavascriptInterface;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.io.IOException;
import java.io.OutputStream;
import org.json.JSONObject;

public final class VisionActivity extends Activity {
    private static final String APP_PAGE = "file:///android_asset/index.html";
    private static final int OPEN_IMAGE = 1;
    private static final int SAVE_IMAGE = 2;
    private WebView web;
    private ValueCallback<Uri[]> selection;
    private String pendingPng;

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        web = new WebView(this);
        web.getSettings().setJavaScriptEnabled(true);
        web.getSettings().setAllowFileAccess(false);
        web.getSettings().setAllowContentAccess(true);
        web.getSettings().setSupportZoom(false);
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return !APP_PAGE.equals(request.getUrl().toString());
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (!request.isForMainFrame() || isFinishing() || isDestroyed()) return;
                new AlertDialog.Builder(VisionActivity.this)
                    .setMessage("无法打开图片裁剪页面")
                    .setPositiveButton("重试", (dialog, which) -> view.loadUrl(APP_PAGE))
                    .setNegativeButton("关闭", (dialog, which) -> finish())
                    .show();
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback,
                                             FileChooserParams parameters) {
                if (selection != null) selection.onReceiveValue(null);
                selection = callback;
                Intent select = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE).setType("image/*");
                try {
                    startActivityForResult(select, OPEN_IMAGE);
                } catch (android.content.ActivityNotFoundException error) {
                    selection = null;
                    callback.onReceiveValue(null);
                    showStatus("系统文件选择器不可用");
                }
                return true;
            }
        });
        web.addJavascriptInterface(new ExportBridge(), "AndroidVision");
        setContentView(web);
        web.loadUrl(APP_PAGE);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent intent) {
        super.onActivityResult(request, result, intent);
        Uri uri = result == RESULT_OK && intent != null ? intent.getData() : null;
        if (request == OPEN_IMAGE && selection != null) {
            ValueCallback<Uri[]> callback = selection;
            selection = null;
            callback.onReceiveValue(uri == null ? null : new Uri[] {uri});
        } else if (request == SAVE_IMAGE) {
            String png = pendingPng;
            pendingPng = null;
            if (uri != null && png != null) {
                new Thread(() -> saveImage(uri, png), "vision-export").start();
            }
        }
    }

    @Override
    protected void onDestroy() {
        if (selection != null) selection.onReceiveValue(null);
        web.removeJavascriptInterface("AndroidVision");
        web.destroy();
        super.onDestroy();
    }

    private void saveImage(Uri uri, String encoded) {
        try (OutputStream output = getContentResolver().openOutputStream(uri, "w")) {
            if (output == null) throw new IOException("Missing output stream");
            output.write(Base64.decode(encoded, Base64.DEFAULT));
            runOnUiThread(() -> showStatus("PNG 已保存"));
        } catch (IOException | IllegalArgumentException | SecurityException error) {
            runOnUiThread(() -> showStatus("无法保存 PNG"));
        }
    }

    private void showStatus(String message) {
        if (!isDestroyed()) {
            web.evaluateJavascript("window.visionSaveResult(" + JSONObject.quote(message) + ")", null);
        }
    }

    public final class ExportBridge {
        @JavascriptInterface
        public void save(String encoded) {
            if (encoded == null || encoded.length() > 24 * 1024 * 1024) return;
            runOnUiThread(() -> {
                if (pendingPng != null || isDestroyed()) return;
                pendingPng = encoded;
                Intent create = new Intent(Intent.ACTION_CREATE_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE).setType("image/png")
                    .putExtra(Intent.EXTRA_TITLE, "crop.png");
                try {
                    startActivityForResult(create, SAVE_IMAGE);
                } catch (android.content.ActivityNotFoundException error) {
                    pendingPng = null;
                    showStatus("系统保存对话框不可用");
                }
            });
        }
    }
}

#if defined(_WIN32)
#include <windows.h>
#include <shellapi.h>
#include <string.h>
#include <wchar.h>

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR arguments, int show) {
    (void)instance;
    (void)previous;
    (void)show;
    wchar_t path[32768];
    DWORD length = GetModuleFileNameW(NULL, path, ARRAYSIZE(path));
    if (length == 0 || length >= ARRAYSIZE(path)) return 1;
    wchar_t *filename = wcsrchr(path, L'\\');
    if (filename == NULL || ARRAYSIZE(path) - (size_t)(filename + 1 - path) < 11) return 1;
    wcscpy(filename + 1, L"index.html");
    if (strcmp(arguments, "--check-bundle") == 0) {
        DWORD attributes = GetFileAttributesW(path);
        return attributes == INVALID_FILE_ATTRIBUTES || (attributes & FILE_ATTRIBUTE_DIRECTORY) ? 1 : 0;
    }
    if ((INT_PTR)ShellExecuteW(NULL, L"open", path, NULL, NULL, SW_SHOWNORMAL) <= 32) {
        MessageBoxW(NULL, L"无法打开 index.html，请保留发行包内的全部文件。", L"Lilyco Vision", MB_ICONERROR);
        return 1;
    }
    return 0;
}
#else
#include <limits.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    char path[PATH_MAX];
    ssize_t length = readlink("/proc/self/exe", path, sizeof(path) - 1);
    if (length <= 0 || (size_t)length >= sizeof(path) - 1) return 1;
    path[length] = '\0';
    char *filename = strrchr(path, '/');
    if (filename == NULL || sizeof(path) - (size_t)(filename + 1 - path) < 11) return 1;
    strcpy(filename + 1, "index.html");
    if (access(path, R_OK) != 0) {
        perror(path);
        return 1;
    }
    if (argc == 2 && strcmp(argv[1], "--check-bundle") == 0) return 0;
    if (argc == 2 && strcmp(argv[1], "--page-path") == 0) {
        puts(path);
        return 0;
    }
    execlp("xdg-open", "xdg-open", path, (char *)NULL);
    perror("xdg-open");
    return 1;
}
#endif

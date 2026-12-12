#include <windows.h>
#include <wchar.h>

enum { path_capacity = 32768 };
static wchar_t base[path_capacity], path[path_capacity], executable[path_capacity];
static wchar_t command[path_capacity];

static int fail(const wchar_t *message) {
    MessageBoxW(NULL, message, L"Rnote Plus Extreme Preview Portable", MB_OK | MB_ICONERROR);
    return 1;
}

static BOOL make_path(wchar_t *result, const wchar_t *relative) {
    return swprintf(result, path_capacity, L"%ls\\%ls", base, relative) >= 0;
}

static BOOL create_folder(const wchar_t *relative) {
    if (!make_path(path, relative)) return FALSE;
    if (CreateDirectoryW(path, NULL)) return TRUE;
    if (GetLastError() != ERROR_ALREADY_EXISTS) return FALSE;
    DWORD attributes = GetFileAttributesW(path);
    return attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY);
}

static BOOL set_path(const wchar_t *variable, const wchar_t *relative) {
    return make_path(path, relative) && SetEnvironmentVariableW(variable, path);
}

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE previous, PWSTR arguments, int show) {
    (void)instance;
    (void)previous;
    (void)show;
    DWORD size = GetModuleFileNameW(NULL, base, path_capacity);
    if (!size || size >= path_capacity) {
        return fail(L"Could not locate the portable folder.");
    }
    wchar_t *filename = wcsrchr(base, L'\\');
    if (!filename) return fail(L"Could not locate the portable folder.");
    *filename = L'\0';

    if (!make_path(executable, L"app\\bin\\rnote-plus-extreme.exe") ||
        GetFileAttributesW(executable) == INVALID_FILE_ATTRIBUTES) {
        return fail(L"Please extract the entire ZIP before opening the portable app.");
    }
    if (!create_folder(L"data") || !create_folder(L"data\\config") ||
        !create_folder(L"data\\cache") || !create_folder(L"data\\local")) {
        return fail(L"Please extract the ZIP to a folder where you can save files.");
    }
    // Keep this launch separate from any installed Plus instance and its settings.
    if (!set_path(L"XDG_CONFIG_HOME", L"data\\config") ||
        !set_path(L"XDG_CACHE_HOME", L"data\\cache") ||
        !set_path(L"XDG_DATA_HOME", L"data\\local") ||
        !set_path(L"FONTCONFIG_PATH", L"app\\etc\\fonts") ||
        !SetEnvironmentVariableW(L"DBUS_SESSION_BUS_ADDRESS", L"disabled:")) {
        return fail(L"Could not configure the portable data folders.");
    }
    // Windows already split off the executable name for wWinMain. Keep the
    // remaining quoting intact, including documents with spaces in the path.
    if (swprintf(command, path_capacity, L"\"%ls\" %ls", executable, arguments) < 0) {
        return fail(L"The file path or command line is too long.");
    }

    STARTUPINFOW startup = { .cb = sizeof(startup) };
    PROCESS_INFORMATION process = {0};
    if (!CreateProcessW(executable, command, NULL, NULL, FALSE, 0, NULL, base,
                        &startup, &process)) {
        wchar_t message[128];
        DWORD code = GetLastError();
        swprintf(message, 128, L"The portable app could not start. Windows error: %lu.", code);
        return fail(message);
    }
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
    return 0;
}

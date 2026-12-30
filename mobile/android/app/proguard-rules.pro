# Keep JNA classes and native methods required by UniFFI Kotlin bindings.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-dontwarn java.awt.**

# Keep generated UniFFI bindings for cuttingmat_ffi.
-keep class uniffi.cuttingmat_ffi.** { *; }

# Keep WallpaperService entry points.
-keep class org.gridmat.GridMatWallpaperService { *; }
-keep class org.gridmat.GridMatConfigActivity { *; }

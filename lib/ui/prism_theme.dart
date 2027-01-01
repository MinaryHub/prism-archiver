// Minimalist Obsidian & Alabaster design tokens and reusable UI primitives for PRISM Archiver.

import 'package:material_ui/material_ui.dart';

class PrismPalette {
  final bool isDark;
  final Color bg;
  final Color headerBg;
  final Color surface;
  final Color surfaceSubtle;
  final Color border;
  final Color borderStrong;
  final Color textPrimary;
  final Color textSecondary;
  final Color textMuted;
  final Color accent;
  final Color accentOn;
  final Color accentSoft;
  final Color success;
  final Color successSoft;
  final Color danger;

  const PrismPalette({
    required this.isDark,
    required this.bg,
    required this.headerBg,
    required this.surface,
    required this.surfaceSubtle,
    required this.border,
    required this.borderStrong,
    required this.textPrimary,
    required this.textSecondary,
    required this.textMuted,
    required this.accent,
    required this.accentOn,
    required this.accentSoft,
    required this.success,
    required this.successSoft,
    required this.danger,
  });

  static const dark = PrismPalette(
    isDark: true,
    bg: Color(0xFF090B10),
    headerBg: Color(0xFF090B10),
    surface: Color(0xFF11141C),
    surfaceSubtle: Color(0xFF171B26),
    border: Color(0xFF1F2533),
    borderStrong: Color(0xFF2D3548),
    textPrimary: Color(0xFFF3F4F6),
    textSecondary: Color(0xFF9CA3AF),
    textMuted: Color(0xFF6B7280),
    accent: Color(0xFF38BDF8),
    accentOn: Color(0xFF04101C),
    accentSoft: Color(0x1F38BDF8),
    success: Color(0xFF34D399),
    successSoft: Color(0x1A34D399),
    danger: Color(0xFFF87171),
  );

  static const light = PrismPalette(
    isDark: false,
    bg: Color(0xFFF6F7FB),
    headerBg: Color(0xFFF6F7FB),
    surface: Color(0xFFFFFFFF),
    surfaceSubtle: Color(0xFFF0F2F7),
    border: Color(0xFFE4E7EE),
    borderStrong: Color(0xFFD1D6E2),
    textPrimary: Color(0xFF0F172A),
    textSecondary: Color(0xFF475569),
    textMuted: Color(0xFF94A3B8),
    accent: Color(0xFF0284C7),
    accentOn: Color(0xFFFFFFFF),
    accentSoft: Color(0x180284C7),
    success: Color(0xFF059669),
    successSoft: Color(0x18059669),
    danger: Color(0xFFDC2626),
  );

  static PrismPalette of(BuildContext context) {
    final scope = context.dependOnInheritedWidgetOfExactType<PrismThemeScope>();
    if (scope != null) return scope.palette;
    final brightness = Theme.of(context).brightness;
    return brightness == Brightness.light ? light : dark;
  }

  static ThemeData buildThemeData(bool isDark) {
    final p = isDark ? dark : light;
    final scheme = ColorScheme.fromSeed(
      seedColor: p.accent,
      brightness: isDark ? Brightness.dark : Brightness.light,
    ).copyWith(
      primary: p.accent,
      onPrimary: p.accentOn,
      surface: p.surface,
      onSurface: p.textPrimary,
      outline: p.border,
      error: p.danger,
    );

    return ThemeData(
      useMaterial3: true,
      brightness: isDark ? Brightness.dark : Brightness.light,
      colorScheme: scheme,
      scaffoldBackgroundColor: p.bg,
      dividerColor: p.border,
      dialogTheme: DialogThemeData(
        backgroundColor: p.surface,
        elevation: 0,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(16),
          side: BorderSide(color: p.border),
        ),
      ),
      snackBarTheme: SnackBarThemeData(
        behavior: SnackBarBehavior.floating,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
        backgroundColor: isDark ? const Color(0xFF1E2534) : const Color(0xFF0F172A),
        contentTextStyle: const TextStyle(color: Colors.white, fontSize: 13),
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: p.surfaceSubtle,
        isDense: true,
        contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
        hintStyle: TextStyle(color: p.textMuted, fontSize: 13),
        labelStyle: TextStyle(color: p.textSecondary, fontSize: 12.5),
        enabledBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(10),
          borderSide: BorderSide(color: p.border),
        ),
        focusedBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(10),
          borderSide: BorderSide(color: p.accent, width: 1.3),
        ),
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(10),
          borderSide: BorderSide(color: p.border),
        ),
      ),
      checkboxTheme: CheckboxThemeData(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(4)),
        side: BorderSide(color: p.borderStrong, width: 1.3),
      ),
    );
  }
}

class PrismThemeScope extends InheritedWidget {
  final PrismPalette palette;

  const PrismThemeScope({
    super.key,
    required this.palette,
    required super.child,
  });

  @override
  bool updateShouldNotify(PrismThemeScope oldWidget) =>
      palette.isDark != oldWidget.palette.isDark;
}

TextStyle tabularStyle([TextStyle? base]) {
  return (base ?? const TextStyle()).copyWith(
    fontFeatures: const [FontFeature.tabularFigures()],
  );
}

class PrismSurface extends StatelessWidget {
  final Widget child;
  final EdgeInsetsGeometry padding;
  final Color? color;
  final Color? borderColor;
  final double radius;

  const PrismSurface({
    super.key,
    required this.child,
    this.padding = const EdgeInsets.all(18),
    this.color,
    this.borderColor,
    this.radius = 14,
  });

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    return Container(
      padding: padding,
      decoration: BoxDecoration(
        color: color ?? p.surface,
        borderRadius: BorderRadius.circular(radius),
        border: Border.all(color: borderColor ?? p.border, width: 1),
      ),
      child: child,
    );
  }
}

class PrismSegmentOption<T> {
  final T value;
  final String label;
  final IconData? icon;

  const PrismSegmentOption({
    required this.value,
    required this.label,
    this.icon,
  });
}

class PrismSegmentedPills<T> extends StatelessWidget {
  final List<PrismSegmentOption<T>> options;
  final T value;
  final ValueChanged<T> onChanged;
  final bool expand;
  final bool compact;

  const PrismSegmentedPills({
    super.key,
    required this.options,
    required this.value,
    required this.onChanged,
    this.expand = false,
    this.compact = false,
  });

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final items = options.map((opt) {
      final active = opt.value == value;
      final pill = InkWell(
        onTap: () => onChanged(opt.value),
        borderRadius: BorderRadius.circular(8),
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 140),
          curve: Curves.easeOut,
          padding: EdgeInsets.symmetric(
            horizontal: compact ? 10 : 13,
            vertical: compact ? 6 : 7,
          ),
          decoration: BoxDecoration(
            color: active
                ? (p.isDark ? p.borderStrong : p.surface)
                : Colors.transparent,
            borderRadius: BorderRadius.circular(8),
            boxShadow: active && !p.isDark
                ? [
                    BoxShadow(
                      color: Colors.black.withValues(alpha: 0.06),
                      blurRadius: 4,
                      offset: const Offset(0, 1),
                    ),
                  ]
                : null,
          ),
          child: Row(
            mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              if (opt.icon != null) ...[
                Icon(
                  opt.icon,
                  size: compact ? 14 : 15,
                  color: active ? p.accent : p.textSecondary,
                ),
                const SizedBox(width: 5),
              ],
              Flexible(
                child: Text(
                  opt.label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: compact ? 12.5 : 13,
                    fontWeight: active ? FontWeight.w600 : FontWeight.w500,
                    color: active ? p.textPrimary : p.textSecondary,
                  ),
                ),
              ),
            ],
          ),
        ),
      );
      return expand ? Expanded(child: pill) : pill;
    }).toList();

    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(
        color: p.surfaceSubtle,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: p.border, width: 1),
      ),
      child: Row(
        mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
        children: items,
      ),
    );
  }
}

class PrismToggleChip extends StatelessWidget {
  final bool selected;
  final String label;
  final IconData icon;
  final ValueChanged<bool> onChanged;

  const PrismToggleChip({
    super.key,
    required this.selected,
    required this.label,
    required this.icon,
    required this.onChanged,
  });

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    return InkWell(
      onTap: () => onChanged(!selected),
      borderRadius: BorderRadius.circular(8),
      child: AnimatedContainer(
        duration: const Duration(milliseconds: 140),
        height: 34,
        padding: const EdgeInsets.symmetric(horizontal: 11),
        decoration: BoxDecoration(
          color: selected ? p.accentSoft : p.surfaceSubtle,
          borderRadius: BorderRadius.circular(8),
          border: Border.all(
            color: selected ? p.accent.withValues(alpha: 0.75) : p.border,
          ),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              icon,
              size: 14,
              color: selected ? p.accent : p.textSecondary,
            ),
            const SizedBox(width: 6),
            Text(
              label,
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                color: selected ? p.textPrimary : p.textSecondary,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class PrismPrimaryButton extends StatelessWidget {
  final VoidCallback? onPressed;
  final String label;
  final IconData? icon;
  final double height;
  final bool expand;

  const PrismPrimaryButton({
    super.key,
    required this.onPressed,
    required this.label,
    this.icon,
    this.height = 40,
    this.expand = false,
  });

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final enabled = onPressed != null;
    final btn = Material(
      color: enabled ? p.accent : p.surfaceSubtle,
      borderRadius: BorderRadius.circular(10),
      child: InkWell(
        onTap: onPressed,
        borderRadius: BorderRadius.circular(10),
        child: Container(
          height: height,
          padding: const EdgeInsets.symmetric(horizontal: 16),
          alignment: expand ? Alignment.center : null,
          child: Row(
            mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              if (icon != null) ...[
                Icon(
                  icon,
                  size: 16,
                  color: enabled ? p.accentOn : p.textMuted,
                ),
                const SizedBox(width: 7),
              ],
              Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: enabled ? p.accentOn : p.textMuted,
                ),
              ),
            ],
          ),
        ),
      ),
    );
    return expand ? SizedBox(width: double.infinity, child: btn) : btn;
  }
}

class PrismGhostButton extends StatelessWidget {
  final VoidCallback? onPressed;
  final String label;
  final IconData? icon;
  final double height;
  final Color? tint;

  const PrismGhostButton({
    super.key,
    required this.onPressed,
    required this.label,
    this.icon,
    this.height = 38,
    this.tint,
  });

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final enabled = onPressed != null;
    final fg = enabled ? (tint ?? p.textPrimary) : p.textMuted;
    return Material(
      color: p.surfaceSubtle,
      borderRadius: BorderRadius.circular(10),
      child: InkWell(
        onTap: onPressed,
        borderRadius: BorderRadius.circular(10),
        child: Container(
          height: height,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(10),
            border: Border.all(
              color: enabled ? p.border : p.border.withValues(alpha: 0.5),
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              if (icon != null) ...[
                Icon(icon, size: 15, color: tint ?? (enabled ? p.textSecondary : p.textMuted)),
                const SizedBox(width: 6),
              ],
              Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13,
                  fontWeight: FontWeight.w500,
                  color: fg,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class PrismBadge extends StatelessWidget {
  final String label;
  final IconData? icon;
  final Color? color;
  final Color? bgColor;

  const PrismBadge({
    super.key,
    required this.label,
    this.icon,
    this.color,
    this.bgColor,
  });

  @override
  Widget build(BuildContext context) {
    final p = PrismPalette.of(context);
    final fg = color ?? p.textSecondary;
    final bg = bgColor ??
        (color != null ? color!.withValues(alpha: 0.14) : p.surfaceSubtle);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3.5),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(
          color: color != null ? color!.withValues(alpha: 0.35) : p.border,
          width: 0.9,
        ),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (icon != null) ...[
            Icon(icon, size: 12, color: fg),
            const SizedBox(width: 4),
          ],
          Text(
            label,
            style: tabularStyle(
              TextStyle(
                fontSize: 11.5,
                fontWeight: FontWeight.w600,
                color: fg,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class PrismSpectrumLine extends StatelessWidget {
  final double height;
  final double radius;

  const PrismSpectrumLine({super.key, this.height = 2, this.radius = 2});

  @override
  Widget build(BuildContext context) {
    return Container(
      height: height,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(radius),
        gradient: const LinearGradient(
          colors: [
            Color(0xFFFF5470),
            Color(0xFFFFB84D),
            Color(0xFF34D399),
            Color(0xFF38BDF8),
            Color(0xFFA78BFA),
          ],
        ),
      ),
    );
  }
}

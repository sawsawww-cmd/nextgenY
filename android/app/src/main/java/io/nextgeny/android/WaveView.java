package io.nextgeny.android;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.View;

final class WaveView extends View {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private int accent;
    private int ink;
    private int surface;
    private int text;
    private double progress = -1;
    private int state;
    private float phase;
    private ValueAnimator animation;

    WaveView(Context context) {
        super(context);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    void colors(int accent, int ink, int surface, int text) {
        this.accent = accent;
        this.ink = ink;
        this.surface = surface;
        this.text = text;
        invalidate();
    }

    void display(int state, double progress) {
        this.state = state;
        this.progress = progress;
        updateAnimation();
        invalidate();
    }

    private void updateAnimation() {
        boolean needed = isAttachedToWindow() && getWindowVisibility() == VISIBLE
                && state == 1 && ValueAnimator.areAnimatorsEnabled();
        if (needed && animation == null) {
            animation = ValueAnimator.ofFloat(0, 1);
            animation.setDuration(1900);
            animation.setRepeatCount(ValueAnimator.INFINITE);
            animation.setInterpolator(input -> input);
            animation.addUpdateListener(event -> {
                phase = (float) event.getAnimatedValue();
                invalidate();
            });
            animation.start();
        } else if (!needed && animation != null) {
            animation.cancel();
            animation = null;
        }
    }

    @Override protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        updateAnimation();
    }

    @Override protected void onDetachedFromWindow() {
        if (animation != null) {
            animation.cancel();
            animation = null;
        }
        super.onDetachedFromWindow();
    }

    @Override protected void onWindowVisibilityChanged(int visibility) {
        super.onWindowVisibilityChanged(visibility);
        updateAnimation();
    }

    @Override protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float width = getWidth();
        float center = width / 2;
        float radius = center - 2;
        if (radius <= 0) return;
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(state == 2 ? accent : surface);
        canvas.drawCircle(center, center, radius, paint);

        if (state == 1 && progress >= 0) {
            int saved = canvas.save();
            path.reset();
            path.addCircle(center, center, radius, Path.Direction.CW);
            canvas.clipPath(path);
            path.reset();
            float level = width * (1 - (float) progress);
            for (int x = 0; x <= width; x += 2) {
                float y = level + (float) Math.sin((x / width + phase) * Math.PI * 2) * width * 0.075f;
                if (x == 0) path.moveTo(x, y);
                else path.lineTo(x, y);
            }
            path.lineTo(width, width);
            path.lineTo(0, width);
            path.close();
            paint.setColor(accent);
            canvas.drawPath(path, paint);
            canvas.restoreToCount(saved);
        }
        paint.setColor(state == 2 ? ink : accent);
        paint.setStrokeWidth(width * 0.055f);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setStrokeJoin(Paint.Join.ROUND);
        paint.setStyle(Paint.Style.STROKE);
        if (state == 2) {
            path.reset();
            path.moveTo(width * .33f, width * .5f);
            path.lineTo(width * .45f, width * .61f);
            path.lineTo(width * .69f, width * .37f);
            canvas.drawPath(path, paint);
        } else if (state == 1 && progress < 0) {
            canvas.drawArc(4, 4, width - 4, width - 4, 360 * phase - 90, 215, false, paint);
        } else if (state == 0) {
            canvas.drawLine(center, width * .30f, center, width * .59f, paint);
            path.reset();
            path.moveTo(width * .39f, width * .49f);
            path.lineTo(center, width * .61f);
            path.lineTo(width * .61f, width * .49f);
            canvas.drawPath(path, paint);
            canvas.drawLine(width * .33f, width * .69f, width * .67f, width * .69f, paint);
        }
        if (state == 1 && progress >= 0) {
            String percent = (int) Math.round(progress * 100) + "%";
            paint.setTextSize(width * .25f);
            paint.setTextAlign(Paint.Align.CENTER);
            paint.setStrokeWidth(2);
            paint.setColor(progress >= .49 ? text : ink);
            canvas.drawText(percent, center, center - (paint.ascent() + paint.descent()) / 2, paint);
            paint.setColor(progress >= .49 ? ink : text);
            paint.setStyle(Paint.Style.FILL);
            canvas.drawText(percent, center, center - (paint.ascent() + paint.descent()) / 2, paint);
        }
    }
}

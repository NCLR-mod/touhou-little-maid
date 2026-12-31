# Picnic basket preview and mat food stacks

Source pin 8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6: ClientItemContainerTooltip.java (c287f7d50463cf58bdfa7273e2c0f65f6a284048), ItemContainerTooltip.java (3d1ec414a6b8464e6b0f24f291431c7559a590ad), PicnicMatRender.java. The original tooltip compacts occupied stacks into one row, 20 pixels per entry and 20 pixels high. Empty containers use the original localized gray empty message, measured in the active font and 10 pixels high. NCLR draws the actual saved stack with native GUI item rendering and decoration plus its count. Both modern container and legacy storage are read through the existing validated decoder; preview never mutates inventory.

The mat's six actual food positions previously drew only one item. Restore the original count/10 additional copies and cumulative sinusoidal local translations and rotations, adapted to the existing NCLR pose. Cap at 99 for engine stack limits; no unrelated model, texture, inventory, recipe, or AI changes. The three source hidden static model parts retain their prior behavior. The original independent 3D portable basket renderer is not implemented here.

Native tests check compact layout, original order and counts on actual decoded ItemStacks, localized empty layout and pile thresholds. Real iOS visual acceptance is pending.

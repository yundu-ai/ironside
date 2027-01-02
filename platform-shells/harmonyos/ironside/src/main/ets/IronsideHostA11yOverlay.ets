// Native ArkUI accessibility overlay projected from the Ironside semantic tree for screen readers.

import { IronsideA11yOverlayItemModel } from './IronsideHostContracts';

@Component
export struct IronsideHostA11yOverlayItemView {
  @ObjectLink item: IronsideA11yOverlayItemModel;
  onActivate: (node: IronsideA11yOverlayItemModel) => void = (_node: IronsideA11yOverlayItemModel): void => {};

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      if (this.item.clickable) {
        Button(this.item.text)
          .type(ButtonType.Normal)
          .width('100%')
          .height('100%')
          .padding(0)
          .borderRadius(0)
          .borderWidth(0)
          .backgroundColor(Color.Transparent)
          .fontSize(1)
          .fontColor(Color.Transparent)
          .accessibilityText(this.item.text)
          .accessibilityDescription(this.item.description)
          .onClick(() => {
            this.onActivate(this.item);
          })
      } else {
        Text(this.item.text)
          .width('100%')
          .height('100%')
          .fontSize(1)
          .fontColor(Color.Transparent)
          .accessibilityLevel('yes')
          .accessibilityText(this.item.text)
          .accessibilityDescription(this.item.description)
      }
    }
    .position({ x: this.item.x, y: this.item.y })
    .width(Math.max(1, this.item.width))
    .height(Math.max(1, this.item.height))
    .hitTestBehavior(HitTestMode.None)
  }
}

@Component
export struct IronsideHostA11yOverlay {
  @Link nodes: IronsideA11yOverlayItemModel[];
  onActivate: (node: IronsideA11yOverlayItemModel) => void = (_node: IronsideA11yOverlayItemModel): void => {};

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      ForEach(
        this.nodes,
        (item: IronsideA11yOverlayItemModel) => {
          IronsideHostA11yOverlayItemView({
            item: item,
            onActivate: (node: IronsideA11yOverlayItemModel): void => {
              this.onActivate(node);
            },
          })
        },
        (item: IronsideA11yOverlayItemModel) => item.key
      )
    }
    .width('100%')
    .height('100%')
    .hitTestBehavior(HitTestMode.None)
  }
}

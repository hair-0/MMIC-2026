import unittest
from xbox_bridge import devices, read_pad
from unittest.mock import Mock


class GamepadTests(unittest.TestCase):
    def test_logical_controls_with_different_physical_counts(self):
        for axes, buttons in [(6, 11), (6, 15), (6, 16), (5, 10)]:
            pg = Mock()
            pg.joystick.get_count.return_value = 1
            device = pg.joystick.Joystick.return_value
            device.get_numaxes.return_value = axes
            device.get_numbuttons.return_value = buttons
            api = Mock()
            info, = devices(pg, api)
            self.assertEqual((info['axes'], info['buttons']), (axes, buttons))
            controller = api.Controller.return_value
            controller.get_axis.side_effect = [-32768, 0, 32767, 0, -1, 16384]
            controller.get_button.side_effect = lambda i: i in (0, 10, 14)
            result = read_pad(controller)
            self.assertTrue(result['a'] and result['rb'] and result['dpright'])
            self.assertEqual((result['lx'], result['rx'], result['lt']), (-1., 1., 0.))
            self.assertAlmostEqual(result['rt'], .5, places=4)
            device.get_button.assert_not_called()
            device.get_axis.assert_not_called()
